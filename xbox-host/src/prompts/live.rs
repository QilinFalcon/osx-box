//! The classes that let a picture on the screen change while it is shown. A live picture holds
//! the picture of every look, and in each frame shows the one of the look that holds now. For
//! that it asks the game for the class `CURRENT`; the host answers with the look's marker.
use super::look::Look;
use super::script::{ANCESTORS_OF_AN_ASSET, Code, Method, Script, does};

pub const CURRENT: &[u8] = b"host_look.Current";
const LIVE_PICTURE: &[u8] = b"host_live.Picture";

/// The empty class that stands for a look.
pub const fn marker(look: Look) -> &'static [u8] {
    match look {
        Look::Xbox => b"host_look.Xbox",
        Look::OnFoot => b"host_look.OnFoot",
        Look::Driving => b"host_look.Driving",
        Look::Flying => b"host_look.Flying",
        Look::Menu => b"host_look.Menu",
        Look::Map => b"host_look.Map",
    }
}

/// What `define` has made, for the pictures.
pub struct Live {
    ancestors: Vec<u32>,
}

/// The markers, and the class above all live pictures.
pub fn define(script: &mut Script) -> Live {
    const LOOKS: u32 = Look::ALL.len() as u32;
    const ENTERS_A_FRAME: &[u8] = b"enterFrame";
    Look::ALL.iter().for_each(|look| script.plain_class(marker(*look), &ANCESTORS_OF_AN_ASSET[..1]));
    let markers = Look::ALL.map(|look| script.name(marker(look)));
    let fields = Look::ALL.map(|look| script.name(format!("hostLook{}", look as usize).as_bytes()));
    let mut name = |name: &str| script.name(name.as_bytes());
    let (goes_on, is_visible) = (name("hostGoesOn"), name("visible"));
    let (add_child, listen) = (name("addChild"), name("addEventListener"));
    let (domain, current_domain) = (name("flash.system.ApplicationDomain"), name("currentDomain"));
    let class_named = name("getDefinition");

    // It is given the class of each look, and one picture of each class comes into it. It
    // listens to every frame, but is not kept for that.
    let mut code = Code::begin().this().then(does::CONSTRUCT_SUPER, &[0]);
    for (given, field) in (1..).zip(fields) {
        code = code.this().local(given).then(does::CONSTRUCT, &[0]).then(does::SET, &[field]);
    }
    for field in fields {
        code = code.this().this().then(does::GET, &[field]).then(does::CALL_WITHOUT_ANSWER, &[add_child, 1]);
    }
    let code = code
        .this()
        .then(does::STRING, &[script.string(ENTERS_A_FRAME)])
        .this()
        .then(does::GET, &[goes_on])
        .then(does::FALSE, &[])
        .then(does::BYTE, &[0])
        .then(does::TRUE, &[])
        .then(does::CALL_WITHOUT_ANSWER, &[listen, 5])
        .this()
        .then(does::NULL, &[])
        .then(does::CALL_WITHOUT_ANSWER, &[goes_on, 1])
        .then(does::RETURN, &[]);
    let constructor = Method { parameters: LOOKS, most_on_the_stack: 8, locals: LOOKS + 1, code };

    // The Xbox's are seen where the answer is no other marker.
    const ANSWER: u32 = 2;
    let mut code = Code::begin()
        .then(does::GET_NAMED, &[domain])
        .then(does::GET, &[current_domain])
        .then(does::STRING, &[script.string(CURRENT)])
        .then(does::CALL, &[class_named, 1])
        .then(does::SET_LOCAL, &[ANSWER]);
    let is_answered = |code: Code, marker: u32| code.local(ANSWER).then(does::GET_NAMED, &[marker]).then(does::IS_THE_SAME, &[]);
    for (field, marker) in fields.into_iter().zip(markers).skip(1) {
        code = is_answered(code.this().then(does::GET, &[field]), marker).then(does::SET, &[is_visible]);
    }
    code = code.this().then(does::GET, &fields[..1]).then(does::TRUE, &[]);
    for marker in &markers[1..] {
        code = is_answered(code, *marker).then(does::NOT, &[]).then(does::AND, &[]);
    }
    let code = code.then(does::TO_BOOLEAN, &[]).then(does::SET, &[is_visible]).then(does::RETURN, &[]);
    let each_frame = Method { parameters: 1, most_on_the_stack: 6, locals: 3, code };

    let mut ancestors = script.names(&ANCESTORS_OF_AN_ASSET[..6]);
    let live = script.name(LIVE_PICTURE);
    script.class(live, &ancestors, constructor, &fields, vec![(goes_on, each_frame)]);
    ancestors.push(live);
    Live { ancestors }
}

impl Live {
    /// A live picture under this name, of these classes in the order of the looks.
    pub fn picture(&self, script: &mut Script, full: &[u8], classes: &[Vec<u8>]) {
        let mut code = Code::begin().this();
        for class in classes {
            code = code.then(does::GET_NAMED, &[script.name(class)]);
        }
        let count = classes.len() as u32;
        let code = code.then(does::CONSTRUCT_SUPER, &[count]).then(does::RETURN, &[]);
        let name = script.name(full);
        script.class(name, &self.ancestors, Method { parameters: 0, most_on_the_stack: count + 1, locals: 1, code }, &[], Vec::new());
    }
}
