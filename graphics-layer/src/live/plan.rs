//! Decides, from what discovery found, where the seams the layer needs are installed. Every
//! call into sga must pass at most one seam, so that no call is ever handled twice. A seam
//! that has no place is an error with its name: the layer has one behaviour, with every seam.
use crate::discovery::{Discovery, NotLocated};
use crate::image::Rva;
use crate::sga::direct_functions::DIRECT_FUNCTIONS;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlannedPlace {
    TableEntry { entry: Rva },
    FunctionEntry { code: Rva },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedSeam {
    pub name: String,
    pub place: PlannedPlace,
}

/// Why a piece of sga gets no seam of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoSeam {
    NotLocated(NotLocated),
    /// The method's code is also a direct function with its own seam, which sees every call.
    CoveredByFunctionSeam {
        function: String,
    },
    /// Neither a direct function sga declares nor a method of one of its interfaces.
    NoPieceOfSga,
}

/// A seam the layer needs that cannot be installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotPlanned {
    pub name: String,
    pub why: NoSeam,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Plan {
    seams: Vec<PlannedSeam>,
    without_a_seam: Vec<(String, NoSeam)>,
}

fn method_seam_name(interface: &str, method: &str) -> String {
    format!("{interface}.{method}")
}

/// Discovery also locates code that is no piece of sga's interface: code it reads field offsets
/// from, or that an answer calls. Only what sga declares gets a seam.
fn is_declared_direct_function(name: &str) -> bool {
    DIRECT_FUNCTIONS.iter().any(|function| function.name == name)
}

/// Where the seams of these names go, in the order of the names; the first that has no
/// place is the error.
pub fn plan_seams<'name>(discovery: &Discovery, names: impl IntoIterator<Item = &'name str>) -> Result<Vec<PlannedSeam>, NotPlanned> {
    let plan = plan_every_seam(discovery);
    let planned = |name: &str| {
        if let Some(seam) = plan.seams.iter().find(|seam| seam.name == name) {
            return Ok(seam.clone());
        }
        let why = plan.without_a_seam.iter().find(|(without, _)| without == name);
        Err(NotPlanned {
            name: name.to_string(),
            why: why.map_or(NoSeam::NoPieceOfSga, |(_, why)| why.clone()),
        })
    };
    names.into_iter().map(planned).collect()
}

fn plan_every_seam(discovery: &Discovery) -> Plan {
    let mut plan = Plan::default();
    let mut function_at: BTreeMap<Rva, &str> = BTreeMap::new();
    let declared_functions = discovery.functions.iter().filter(|(name, _)| is_declared_direct_function(name));
    for (name, location) in declared_functions {
        match location {
            Ok(code) => {
                function_at.insert(*code, name);
                plan.seams.push(PlannedSeam {
                    name: name.clone(),
                    place: PlannedPlace::FunctionEntry { code: *code },
                });
            }
            Err(reason) => plan.without_a_seam.push((name.clone(), NoSeam::NotLocated(reason.clone()))),
        }
    }
    for interface in &discovery.interfaces {
        for method in &interface.methods {
            let name = method_seam_name(&interface.name, &method.name);
            match &method.location {
                Err(reason) => plan.without_a_seam.push((name, NoSeam::NotLocated(reason.clone()))),
                Ok(location) => match function_at.get(&location.code) {
                    Some(function) => plan.without_a_seam.push((
                        name,
                        NoSeam::CoveredByFunctionSeam {
                            function: function.to_string(),
                        },
                    )),
                    None => plan.seams.push(PlannedSeam {
                        name,
                        place: PlannedPlace::TableEntry {
                            entry: location.table_entry,
                        },
                    }),
                },
            }
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::{LocatedInterface, LocatedMethod, MethodLocation};

    fn discovery() -> Discovery {
        let method = |name: &str, location| LocatedMethod {
            name: name.to_string(),
            location,
        };
        Discovery {
            interfaces: vec![LocatedInterface {
                name: "graphics".into(),
                methods: vec![
                    method(
                        "bind",
                        Ok(MethodLocation {
                            table_entry: 0x9000,
                            code: 0x1000,
                        }),
                    ),
                    method(
                        "copy",
                        Ok(MethodLocation {
                            table_entry: 0x9008,
                            code: 0x2000,
                        }),
                    ),
                    method("changed", Err(NotLocated::CodeDiffers)),
                ],
            }],
            functions: BTreeMap::from([
                ("copy".to_string(), Ok(0x2000)),
                ("clear".to_string(), Err(NotLocated::NoCandidate)),
            ]),
            look_alikes: Vec::new(),
            fields: BTreeMap::new(),
        }
    }

    #[test]
    fn located_methods_and_functions_get_seams_in_the_order_asked() {
        assert_eq!(
            plan_seams(&discovery(), ["graphics.bind", "copy"]),
            Ok(vec![
                PlannedSeam {
                    name: "graphics.bind".into(),
                    place: PlannedPlace::TableEntry { entry: 0x9000 }
                },
                PlannedSeam {
                    name: "copy".into(),
                    place: PlannedPlace::FunctionEntry { code: 0x2000 }
                },
            ])
        );
    }

    fn not_planned(discovery: &Discovery, name: &str) -> Option<NoSeam> {
        plan_seams(discovery, ["copy", name]).err().map(|not_planned| {
            assert_eq!(not_planned.name, name);
            not_planned.why
        })
    }

    #[test]
    fn located_code_that_sga_does_not_declare_gets_no_seam() {
        let mut discovery = discovery();
        discovery.functions.insert("a_helper_read_for_its_operands".to_string(), Ok(0x3000));
        assert_eq!(
            not_planned(&discovery, "a_helper_read_for_its_operands"),
            Some(NoSeam::NoPieceOfSga)
        );
    }

    #[test]
    fn code_reached_both_ways_gets_one_seam() {
        assert_eq!(
            not_planned(&discovery(), "graphics.copy"),
            Some(NoSeam::CoveredByFunctionSeam { function: "copy".into() })
        );
    }

    #[test]
    fn what_was_not_located_ends_the_plan_with_its_name_and_the_reason() {
        let discovery = discovery();
        assert_eq!(
            not_planned(&discovery, "graphics.changed"),
            Some(NoSeam::NotLocated(NotLocated::CodeDiffers))
        );
        assert_eq!(not_planned(&discovery, "clear"), Some(NoSeam::NotLocated(NotLocated::NoCandidate)));
    }
}
