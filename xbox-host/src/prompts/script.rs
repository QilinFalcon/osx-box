//! Classes for the movies of the game's menus, as compiled ActionScript 3 (the public AVM2
//! format, version 46.16, which the game's movies have): a small writer, and other names for
//! classes a movie has already.
//!
//! How deep the scopes are follows how the game's own classes are compiled: a class with `k`
//! ancestors begins at `k + 2`, its constructor and methods at `k + 3`, each with one scope
//! more; the script that defines it begins at 1 and adds the global object and each ancestor.

/// The numbers of the instructions.
pub mod does {
    pub const POP_SCOPE: u8 = 0x1d;
    pub const NULL: u8 = 0x20;
    pub const BYTE: u8 = 0x24;
    pub const TRUE: u8 = 0x26;
    pub const FALSE: u8 = 0x27;
    pub const STRING: u8 = 0x2c;
    pub const PUSH_SCOPE: u8 = 0x30;
    pub const CONSTRUCT: u8 = 0x42;
    pub const CALL: u8 = 0x46;
    pub const RETURN: u8 = 0x47;
    pub const CONSTRUCT_SUPER: u8 = 0x49;
    pub const CALL_WITHOUT_ANSWER: u8 = 0x4f;
    pub const NEW_CLASS: u8 = 0x58;
    pub const FIND: u8 = 0x5d;
    pub const GET_NAMED: u8 = 0x60;
    pub const SET: u8 = 0x61;
    pub const GET_LOCAL: u8 = 0x62;
    pub const SET_LOCAL: u8 = 0x63;
    pub const GET: u8 = 0x66;
    pub const SET_FIRST: u8 = 0x68;
    pub const TO_BOOLEAN: u8 = 0x76;
    pub const NOT: u8 = 0x96;
    pub const AND: u8 = 0xa8;
    pub const IS_THE_SAME: u8 = 0xac;
}

const VERSION: [u8; 4] = [16, 0, 46, 0];
const PACKAGE: u8 = 0x16;
const NAME_IN_A_NAMESPACE: u8 = 0x07;

/// Seven bits in a byte, the lowest first.
fn put(out: &mut Vec<u8>, mut value: u32) {
    while value > 0x7f {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// The place in the list, where 0 stands for none.
fn place_of<T: PartialEq>(list: &mut Vec<T>, wanted: T) -> u32 {
    let place = list.iter().position(|known| *known == wanted).unwrap_or_else(|| {
        list.push(wanted);
        list.len() - 1
    });
    place as u32 + 1
}

/// The instructions of a method.
#[derive(Clone, Default)]
pub struct Code(Vec<u8>);

impl Code {
    /// Every method begins with its object as the scope.
    pub fn begin() -> Self {
        Self::default().this().then(does::PUSH_SCOPE, &[])
    }

    pub fn then(mut self, instruction: u8, operands: &[u32]) -> Self {
        self.0.push(instruction);
        operands.iter().for_each(|operand| put(&mut self.0, *operand));
        self
    }

    pub fn this(self) -> Self {
        self.local(0)
    }

    pub fn local(self, which: u32) -> Self {
        if which < 4 { self.then(0xd0 + which as u8, &[]) } else { self.then(does::GET_LOCAL, &[which]) }
    }
}

pub struct Method {
    pub parameters: u32,
    pub most_on_the_stack: u32,
    /// With `this` and the parameters.
    pub locals: u32,
    pub code: Code,
}

impl Method {
    /// The constructor that only calls that of the class above.
    fn plain() -> Self {
        let code = Code::begin().this().then(does::CONSTRUCT_SUPER, &[0]).then(does::RETURN, &[]);
        Self { parameters: 0, most_on_the_stack: 1, locals: 1, code }
    }
}

/// Everything in it is named by its place in the list of names, of strings, or of methods.
struct Class {
    name: u32,
    /// From the outermost to its own base.
    ancestors: Vec<u32>,
    constructor: u32,
    first_run: u32,
    fields: Vec<u32>,
    methods: Vec<(u32, u32)>,
}

pub const ANCESTORS_OF_AN_ASSET: [&[u8]; 7] = [
    b"Object",
    b"flash.events.EventDispatcher",
    b"flash.display.DisplayObject",
    b"flash.display.InteractiveObject",
    b"flash.display.DisplayObjectContainer",
    b"flash.display.Sprite",
    b"mx.core.SpriteAsset",
];

#[derive(Default)]
pub struct Script {
    strings: Vec<Vec<u8>>,
    packages: Vec<u32>,
    /// The package and the name in it.
    names: Vec<(u32, u32)>,
    /// With the depth of the scopes it begins at and the deepest.
    methods: Vec<(Method, u32, u32)>,
    classes: Vec<Class>,
}

/// The package and the name in it; no package for a name without a dot.
fn parts(full: &[u8]) -> (&[u8], &[u8]) {
    match full.iter().rposition(|byte| *byte == b'.') {
        Some(dot) => (&full[..dot], &full[dot + 1..]),
        None => (b"", full),
    }
}

impl Script {
    pub fn string(&mut self, text: &[u8]) -> u32 {
        place_of(&mut self.strings, text.to_vec())
    }

    pub fn name(&mut self, full: &[u8]) -> u32 {
        let (package, name) = parts(full);
        let (package, name) = (self.string(package), self.string(name));
        let package = place_of(&mut self.packages, package);
        place_of(&mut self.names, (package, name))
    }

    pub fn names(&mut self, all: &[&[u8]]) -> Vec<u32> {
        all.iter().map(|name| self.name(name)).collect()
    }

    fn method(&mut self, method: Method, begins: u32, deepest: u32) -> u32 {
        self.methods.push((method, begins, deepest));
        self.methods.len() as u32 - 1
    }

    pub fn class(&mut self, name: u32, ancestors: &[u32], constructor: Method, fields: &[u32], methods: Vec<(u32, Method)>) {
        let depth = ancestors.len() as u32;
        let first_run = Method { parameters: 0, most_on_the_stack: 1, locals: 1, code: Code::begin().then(does::RETURN, &[]) };
        let first_run = self.method(first_run, depth + 2, depth + 3);
        let constructor = self.method(constructor, depth + 3, depth + 4);
        let methods = methods.into_iter().map(|(name, method)| (name, self.method(method, depth + 3, depth + 4))).collect();
        self.classes.push(Class { name, ancestors: ancestors.to_vec(), constructor, first_run, fields: fields.to_vec(), methods });
    }

    /// A class that adds nothing to the last of its ancestors.
    pub fn plain_class(&mut self, full: &[u8], ancestors: &[&[u8]]) {
        let (name, ancestors) = (self.name(full), self.names(ancestors));
        self.class(name, &ancestors, Method::plain(), &[], Vec::new());
    }

    /// The method that defines a class.
    fn defining(&mut self, index: usize) -> u32 {
        let Class { name, ancestors, .. } = &self.classes[index];
        let mut code = Code::begin().then(does::FIND, &[*name]);
        for ancestor in ancestors {
            code = code.then(does::GET_NAMED, &[*ancestor]).then(does::PUSH_SCOPE, &[]);
        }
        code = code.then(does::GET_NAMED, &ancestors[ancestors.len() - 1..]).then(does::NEW_CLASS, &[index as u32]);
        for _ in ancestors {
            code = code.then(does::POP_SCOPE, &[]);
        }
        let deepest = ancestors.len() as u32 + 2;
        let code = code.then(does::SET_FIRST, &[*name]).then(does::RETURN, &[]);
        self.method(Method { parameters: 0, most_on_the_stack: 2, locals: 1, code }, 1, deepest)
    }

    /// The body of a movie's tag, with a script for each class that runs when it is asked for.
    pub fn written(mut self) -> Vec<u8> {
        const IS_SEALED: u8 = 1;
        const IS_A_METHOD: u8 = 1;
        const IS_A_CLASS: u8 = 4;
        let defining: Vec<u32> = (0..self.classes.len()).map(|index| self.defining(index)).collect();

        // Runs when asked for, without a name; no whole numbers and no fractions.
        let mut out = [&1_u32.to_le_bytes()[..], &[0], &VERSION, &[0, 0, 0]].concat();
        put_strings(&mut out, &self.strings);
        put(&mut out, self.packages.len() as u32 + 1);
        for package in &self.packages {
            out.push(PACKAGE);
            put(&mut out, *package);
        }
        // No sets of namespaces.
        out.push(0);
        put(&mut out, self.names.len() as u32 + 1);
        for (package, name) in &self.names {
            out.push(NAME_IN_A_NAMESPACE);
            put(&mut out, *package);
            put(&mut out, *name);
        }
        put(&mut out, self.methods.len() as u32);
        for (method, ..) in &self.methods {
            put(&mut out, method.parameters);
            // The types of the answer and of each parameter: any. No name, nothing special.
            out.extend(std::iter::repeat_n(0, method.parameters as usize + 3));
        }
        // No remarks.
        out.push(0);
        put(&mut out, self.classes.len() as u32);
        for class in &self.classes {
            put(&mut out, class.name);
            put(&mut out, class.ancestors[class.ancestors.len() - 1]);
            out.extend([IS_SEALED, 0]);
            put(&mut out, class.constructor);
            put(&mut out, (class.fields.len() + class.methods.len()) as u32);
            for field in &class.fields {
                put(&mut out, *field);
                // A field at a place the game chooses, of any type and without a value.
                out.extend([0; 4]);
            }
            for (name, method) in &class.methods {
                put(&mut out, *name);
                out.extend([IS_A_METHOD, 0]);
                put(&mut out, *method);
            }
        }
        for class in &self.classes {
            put(&mut out, class.first_run);
            out.push(0);
        }
        put(&mut out, self.classes.len() as u32);
        for ((index, class), script) in (0..).zip(&self.classes).zip(&defining) {
            put(&mut out, *script);
            out.push(1);
            put(&mut out, class.name);
            out.extend([IS_A_CLASS, 1]);
            put(&mut out, index);
        }
        put(&mut out, self.methods.len() as u32);
        for (index, (method, begins, deepest)) in (0..).zip(&self.methods) {
            [index, method.most_on_the_stack, method.locals, *begins, *deepest, method.code.0.len() as u32]
                .into_iter()
                .for_each(|value| put(&mut out, value));
            out.extend(&method.code.0);
            // Nothing is caught, no fields of its own.
            out.extend([0, 0]);
        }
        out
    }
}

fn put_strings(out: &mut Vec<u8>, strings: &[Vec<u8>]) {
    put(out, strings.len() as u32 + 1);
    for text in strings {
        put(out, text.len() as u32);
        out.extend(text);
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, byte_count: usize) -> Option<&'a [u8]> {
        let taken = self.bytes.get(self.at..self.at.checked_add(byte_count)?)?;
        self.at += byte_count;
        Some(taken)
    }

    fn value(&mut self) -> Option<u32> {
        let mut value = 0;
        for shift in (0..35).step_by(7) {
            let byte = self.take(1)?[0];
            value |= u32::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    fn values(&mut self, count: u32) -> Option<()> {
        (0..count).try_for_each(|_| self.value().map(drop))
    }

    /// The first of each list is not written.
    fn list<T>(&mut self, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (1..self.value()?).map(|_| one(self)).collect()
    }
}

/// The script with other names for those of its classes in `renamed`: only the name in its
/// package changes, and every place in every list stays. Nothing for a script of another form.
pub fn with_other_names(body: &[u8], renamed: &[&[u8]]) -> Option<Vec<u8>> {
    let mut read = Reader { bytes: body, at: 0 };
    read.take(4)?;
    while read.take(1)? != [0] {}
    if read.take(VERSION.len())? != VERSION {
        return None;
    }
    // The whole numbers, with a sign and without, and the fractions.
    read.list(Reader::value)?;
    read.list(Reader::value)?;
    read.list(|read| read.take(8))?;
    let strings_begin = read.at;
    let mut strings = read.list(|read| {
        let byte_count = read.value()?;
        Some(read.take(byte_count as usize)?.to_vec())
    })?;
    let strings_end = read.at;
    let packages = read.list(|read| matches!(read.take(1)?[0], 0x05 | 0x08 | 0x16..=0x1a).then(|| read.value())?)?;
    read.list(|read| {
        let count = read.value()?;
        read.values(count)
    })?;

    let names_begin = read.at;
    let mut names = Vec::new();
    let count = read.value()?;
    put(&mut names, count);
    let mut is_changed = false;
    for _ in 1..count {
        let begins = read.at;
        let kind = read.take(1)?[0];
        match kind {
            NAME_IN_A_NAMESPACE | 0x0d => {
                let (package, name) = (read.value()?, read.value()?);
                let of = |strings: &[Vec<u8>], place: u32| Some(strings.get((place as usize).checked_sub(1)?)?.clone());
                let in_package = (package as usize).checked_sub(1).and_then(|place| packages.get(place)).copied().unwrap_or(0);
                let full = (of(&strings, in_package).unwrap_or_default(), of(&strings, name).unwrap_or_default());
                let is_renamed = renamed.iter().any(|class| parts(class) == (&full.0, &full.1));
                let name = if is_renamed { place_of(&mut strings, [b"Stored_", &full.1[..]].concat()) } else { name };
                is_changed |= is_renamed;
                names.push(kind);
                put(&mut names, package);
                put(&mut names, name);
                continue;
            }
            0x11 | 0x12 => {}
            0x0f | 0x10 | 0x1b | 0x1c => read.values(1)?,
            0x09 | 0x0e => read.values(2)?,
            0x1d => {
                read.value()?;
                let count = read.value()?;
                read.values(count)?;
            }
            _ => return None,
        }
        names.extend(&body[begins..read.at]);
    }
    if !is_changed {
        return Some(body.to_vec());
    }
    let mut out = body[..strings_begin].to_vec();
    put_strings(&mut out, &strings);
    out.extend(&body[strings_end..names_begin]);
    out.extend(names);
    out.extend(&body[read.at..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of_classes(names: &[&str]) -> Vec<u8> {
        let mut script = Script::default();
        names.iter().for_each(|name| script.plain_class(name.as_bytes(), &ANCESTORS_OF_AN_ASSET));
        script.written()
    }

    #[test]
    fn a_renamed_class_leaves_the_others_and_all_places_as_they_are() {
        // The same name in two packages is one string.
        let before = of_classes(&["one.Button_30", "other.Button_30"]);
        let after = with_other_names(&before, &[b"one.Button_30"]).unwrap();
        let mut wanted = Script::default();
        ["one.Button_30", "other.Button_30"].iter().for_each(|name| wanted.plain_class(name.as_bytes(), &ANCESTORS_OF_AN_ASSET));
        wanted.names[0].1 = wanted.strings.len() as u32 + 1;
        wanted.strings.push(b"Stored_Button_30".to_vec());
        assert_eq!(after, wanted.written());
        assert_eq!(with_other_names(&before, &[b"none.Button_30"]), Some(before));
    }

    #[test]
    fn a_script_of_another_form_is_refused_wherever_it_is_cut() {
        let good = of_classes(&["one.Button_30"]);
        assert_eq!(with_other_names(&[0, 0, 0, 0, 0, 17, 0, 46, 0, 0, 0, 0], &[]), None);
        // As far as the names of the first class's base.
        assert!((0..150).all(|end| with_other_names(&good[..end], &[b"one.Button_30"]).is_none()));
    }

    #[test]
    fn a_plain_class_is_compiled_as_the_games_own_are() {
        let mut script = Script::default();
        script.plain_class(b"one.Button", &ANCESTORS_OF_AN_ASSET);
        let depths: Vec<_> = script.methods.iter().map(|(_, begins, deepest)| (*begins, *deepest)).collect();
        assert_eq!(depths, [(9, 10), (10, 11)]);
        assert_eq!(script.methods[1].0.code.0, [0xd0, 0x30, 0xd0, 0x49, 0, 0x47]);
        script.defining(0);
        assert_eq!((script.methods[2].1, script.methods[2].2), (1, 9));
    }
}
