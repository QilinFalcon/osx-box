//! Reads field offsets from the operands of the code that was located.
use super::{Located, LocatedInterface, NotLocated};
use crate::description::{CodeName, FieldDescription, Witness, WitnessOperand};
use crate::image::Rva;
use crate::shape::ShapeReader;
use std::collections::BTreeMap;

fn code_of(code: &CodeName, interfaces: &[LocatedInterface], functions: &BTreeMap<String, Located<Rva>>) -> Option<Rva> {
    match code {
        CodeName::Function(name) => functions.get(name)?.as_ref().ok().copied(),
        CodeName::Method { interface, method } => {
            let interface = interfaces.iter().find(|located| &located.name == interface)?;
            interface.method(method)?.as_ref().ok().map(|location| location.code)
        }
    }
}

fn read_witness(
    shapes: &mut ShapeReader<'_, '_>,
    witness: &Witness,
    interfaces: &[LocatedInterface],
    functions: &BTreeMap<String, Located<Rva>>,
) -> Located<i64> {
    let code = code_of(&witness.code, interfaces, functions).ok_or(NotLocated::WitnessCodeNotLocated)?;
    let shape = shapes.shape(code).ok_or(NotLocated::WitnessCodeNotLocated)?;
    let instruction = shape
        .instructions
        .get(witness.instruction_index)
        .ok_or(NotLocated::WitnessOperandMissing)?;
    let value = match witness.operand {
        WitnessOperand::MemoryDisplacement => instruction.memory_displacement,
        WitnessOperand::Immediate => instruction.immediate,
        WitnessOperand::ReferencedData => instruction.referenced_data.map(i64::from),
        WitnessOperand::IndexMultiple => instruction.index_multiple,
    };
    value.ok_or(NotLocated::WitnessOperandMissing)
}

/// A field is known when every witness can be read and all of them give the same value.
fn read_field(
    shapes: &mut ShapeReader<'_, '_>,
    field: &FieldDescription,
    interfaces: &[LocatedInterface],
    functions: &BTreeMap<String, Located<Rva>>,
) -> Located<i64> {
    let mut agreed: Option<i64> = None;
    for witness in &field.witnesses {
        let value = read_witness(shapes, witness, interfaces, functions)?;
        if agreed.is_some_and(|earlier| earlier != value) {
            return Err(NotLocated::WitnessesDisagree);
        }
        agreed = Some(value);
    }
    agreed.ok_or(NotLocated::NoWitness)
}

pub(super) fn read_fields(
    shapes: &mut ShapeReader<'_, '_>,
    fields: &[FieldDescription],
    interfaces: &[LocatedInterface],
    functions: &BTreeMap<String, Located<Rva>>,
) -> BTreeMap<String, Located<i64>> {
    fields
        .iter()
        .map(|field| (field.name.clone(), read_field(shapes, field, interfaces, functions)))
        .collect()
}
