//! Decoder of the binary messages inside `.fig` files.
//!
//! They use the Kiwi encoding: the file carries the schema of its own data,
//! so fields are found by name and new ones do not stop an older reader. Data
//! is untrusted: every count, index and depth is checked.

use serde_json::{Map, Value};

/// Deepest nesting of messages that is followed.
const MAX_DEPTH: usize = 64;
/// Most values kept from one message.
const MAX_VALUES: usize = 16_000_000;

/// Why a message could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KiwiError {
    /// The data ends too soon or breaks the encoding.
    Damaged,
    /// There is more than a file of a sensible size has.
    TooLarge,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Enum,
    Struct,
    Message,
}

#[derive(Clone, Copy)]
enum Type {
    Bool,
    Byte,
    Int,
    Uint,
    Float,
    Text,
    Int64,
    Uint64,
    Defined(usize),
}

struct Field {
    name: String,
    kind: Type,
    list: bool,
    id: u64,
    kept: bool,
}

struct Definition {
    name: String,
    kind: Kind,
    fields: Vec<Field>,
}

/// What a file says about its own data.
pub(crate) struct Schema(Vec<Definition>);

struct Reader<'a> {
    data: &'a [u8],
    values: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, values: 0 }
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], KiwiError> {
        let (taken, rest) = self
            .data
            .split_at_checked(count)
            .ok_or(KiwiError::Damaged)?;
        self.data = rest;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8, KiwiError> {
        Ok(self.take(1)?[0])
    }

    fn uint(&mut self) -> Result<u64, KiwiError> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            // The ninth byte of a 64-bit number uses its eight bits.
            if shift == 56 {
                return Ok(value | u64::from(byte) << 56);
            }
            value |= u64::from(byte & 127) << shift;
            if byte < 128 {
                break;
            }
        }
        Ok(value)
    }

    fn int(&mut self) -> Result<i64, KiwiError> {
        let value = self.uint()?;
        Ok((value >> 1) as i64 ^ -((value & 1) as i64))
    }

    fn float(&mut self) -> Result<f32, KiwiError> {
        // Zero takes one byte; the exponent of the rest comes first.
        if self.data.first() == Some(&0) {
            self.take(1)?;
            return Ok(0.0);
        }
        let bytes = self.take(4)?;
        let bits = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        Ok(f32::from_bits(bits.rotate_left(23)))
    }

    fn text(&mut self) -> Result<&'a [u8], KiwiError> {
        let end = self
            .data
            .iter()
            .position(|byte| *byte == 0)
            .ok_or(KiwiError::Damaged)?;
        let text = self.take(end)?;
        self.take(1)?;
        Ok(text)
    }

    /// How many elements follow. Every one takes a byte at least.
    fn count(&mut self) -> Result<usize, KiwiError> {
        let count = usize::try_from(self.uint()?).map_err(|_| KiwiError::Damaged)?;
        if count > self.data.len() {
            return Err(KiwiError::Damaged);
        }
        Ok(count)
    }
}

impl Schema {
    /// Read a schema. `keep` says, from the names of a type and of one of
    /// its fields, whether the field is of interest; others are skipped.
    pub fn read(data: &[u8], keep: impl Fn(&str, &str) -> bool) -> Result<Self, KiwiError> {
        let mut reader = Reader::new(data);
        let name = |reader: &mut Reader| -> Result<String, KiwiError> {
            Ok(String::from_utf8_lossy(reader.text()?).into_owned())
        };
        let count = reader.count()?;
        let mut definitions = Vec::new();
        for _ in 0..count {
            let type_name = name(&mut reader)?;
            let kind = match reader.byte()? {
                0 => Kind::Enum,
                1 => Kind::Struct,
                2 => Kind::Message,
                _ => return Err(KiwiError::Damaged),
            };
            let mut fields = Vec::new();
            for _ in 0..reader.count()? {
                let field = name(&mut reader)?;
                let kind = match reader.int()? {
                    -1 => Type::Bool,
                    -2 => Type::Byte,
                    -3 => Type::Int,
                    -4 => Type::Uint,
                    -5 => Type::Float,
                    -6 => Type::Text,
                    -7 => Type::Int64,
                    -8 => Type::Uint64,
                    index => match usize::try_from(index) {
                        Ok(index) if index < count => Type::Defined(index),
                        _ => return Err(KiwiError::Damaged),
                    },
                };
                let list = reader.byte()? != 0;
                fields.push(Field {
                    kept: keep(&type_name, &field),
                    name: field,
                    kind,
                    list,
                    id: reader.uint()?,
                });
            }
            // Without fields a list of them would take no space at all.
            if kind == Kind::Struct && fields.is_empty() {
                return Err(KiwiError::Damaged);
            }
            definitions.push(Definition {
                name: type_name,
                kind,
                fields,
            });
        }
        Ok(Self(definitions))
    }

    /// Decode a message of the type called `name`.
    ///
    /// Lists of bytes become hexadecimal text, identifiers `session:local`,
    /// and paths of identifiers are joined with `;`, as the REST API does.
    pub fn decode(&self, name: &str, data: &[u8]) -> Result<Value, KiwiError> {
        let index = self
            .0
            .iter()
            .position(|definition| definition.name == name)
            .ok_or(KiwiError::Damaged)?;
        self.value(&mut Reader::new(data), Type::Defined(index), true, 0)
    }

    /// Read a value; if it is not `kept`, only go past it.
    fn value(
        &self,
        reader: &mut Reader,
        kind: Type,
        kept: bool,
        depth: usize,
    ) -> Result<Value, KiwiError> {
        if kept {
            reader.values += 1;
            if reader.values > MAX_VALUES {
                return Err(KiwiError::TooLarge);
            }
        }
        Ok(match kind {
            Type::Bool => Value::Bool(reader.byte()? != 0),
            Type::Byte => reader.byte()?.into(),
            Type::Int | Type::Int64 => reader.int()?.into(),
            Type::Uint | Type::Uint64 => reader.uint()?.into(),
            Type::Float => f64::from(reader.float()?).into(),
            Type::Text => {
                let text = reader.text()?;
                if kept {
                    String::from_utf8_lossy(text).into()
                } else {
                    Value::Null
                }
            }
            Type::Defined(index) => {
                if depth >= MAX_DEPTH {
                    return Err(KiwiError::TooLarge);
                }
                let definition = &self.0[index];
                self.defined(reader, definition, kept, depth + 1)?
            }
        })
    }

    fn defined(
        &self,
        reader: &mut Reader,
        definition: &Definition,
        kept: bool,
        depth: usize,
    ) -> Result<Value, KiwiError> {
        let mut fields = Map::new();
        match definition.kind {
            Kind::Enum => {
                let value = reader.uint()?;
                return Ok(definition
                    .fields
                    .iter()
                    .find(|field| field.id == value)
                    .filter(|_| kept)
                    .map_or(Value::Null, |field| field.name.as_str().into()));
            }
            Kind::Struct => {
                if definition.name == "GUID" && definition.fields.len() == 2 {
                    let (session, local) = (reader.uint()?, reader.uint()?);
                    return Ok(if kept {
                        format!("{session}:{local}").into()
                    } else {
                        Value::Null
                    });
                }
                for field in &definition.fields {
                    let value = self.field(reader, field, kept, depth)?;
                    if kept && field.kept {
                        fields.insert(field.name.clone(), value);
                    }
                }
            }
            Kind::Message => loop {
                let id = reader.uint()?;
                if id == 0 {
                    break;
                }
                let field = definition
                    .fields
                    .iter()
                    .find(|field| field.id == id)
                    .ok_or(KiwiError::Damaged)?;
                let value = self.field(reader, field, kept, depth)?;
                if kept && field.kept {
                    fields.insert(field.name.clone(), value);
                }
            },
        }
        if !kept {
            return Ok(Value::Null);
        }
        if definition.name == "GUIDPath" {
            let path: Vec<&str> = fields
                .get("guids")
                .and_then(Value::as_array)
                .map(|guids| guids.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            return Ok(path.join(";").into());
        }
        Ok(Value::Object(fields))
    }

    fn field(
        &self,
        reader: &mut Reader,
        field: &Field,
        kept: bool,
        depth: usize,
    ) -> Result<Value, KiwiError> {
        let kept = kept && field.kept;
        if !field.list {
            return self.value(reader, field.kind, kept, depth);
        }
        let count = reader.count()?;
        if matches!(field.kind, Type::Byte) {
            let bytes = reader.take(count)?;
            return Ok(if kept { hex(bytes).into() } else { Value::Null });
        }
        let mut list = Vec::new();
        for _ in 0..count {
            let value = self.value(reader, field.kind, kept, depth)?;
            if kept {
                list.push(value);
            }
        }
        Ok(Value::Array(list))
    }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(DIGITS[usize::from(byte >> 4)].into());
        text.push(DIGITS[usize::from(byte & 15)].into());
    }
    text
}

/// The bytes that [`hex`] wrote.
pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    let digit = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
    text.as_bytes()
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(*pair.get(1)?)?))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    /// Writes schemas and messages for the tests.
    #[derive(Default)]
    pub(crate) struct Writer(pub Vec<u8>);

    impl Writer {
        pub fn uint(&mut self, mut value: u64) -> &mut Self {
            while value > 127 {
                self.0.push(value as u8 | 128);
                value >>= 7;
            }
            self.0.push(value as u8);
            self
        }

        pub fn text(&mut self, text: &str) -> &mut Self {
            self.0.extend(text.as_bytes());
            self.0.push(0);
            self
        }

        pub fn float(&mut self, value: f32) -> &mut Self {
            if value == 0.0 {
                self.0.push(0);
            } else {
                let bits = value.to_bits().rotate_right(23);
                self.0.extend(bits.to_le_bytes());
            }
            self
        }
    }

    /// A schema from `Type kind field:type field:type[]`, one per line, with
    /// fields numbered from 1 (enums from 0).
    pub(crate) fn schema(text: &str) -> Vec<u8> {
        const PLAIN: [&str; 8] = [
            "bool", "byte", "int", "uint", "float", "string", "int64", "uint64",
        ];
        let lines: Vec<Vec<&str>> = text
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>())
            .filter(|line| !line.is_empty())
            .collect();
        let mut writer = Writer::default();
        writer.uint(lines.len() as u64);
        for line in &lines {
            let kind = ["enum", "struct", "message"]
                .iter()
                .position(|kind| *kind == line[1])
                .unwrap();
            writer.text(line[0]).0.push(kind as u8);
            writer.uint(line.len() as u64 - 2);
            for (index, field) in line[2..].iter().enumerate() {
                let (name, kind_name) = field.split_once(':').unwrap_or((field, "uint"));
                let element = kind_name.trim_end_matches("[]");
                writer.text(name);
                match PLAIN.iter().position(|plain| *plain == element) {
                    Some(plain) => writer.uint(plain as u64 * 2 + 1),
                    None => {
                        let index = lines.iter().position(|line| line[0] == element).unwrap();
                        writer.uint(index as u64 * 2)
                    }
                };
                writer.0.push(u8::from(element != kind_name));
                writer.uint(index as u64 + u64::from(kind != 0));
            }
        }
        writer.0
    }

    impl Schema {
        /// The opposite of [`Schema::decode`], for test files.
        pub fn encode(&self, name: &str, value: &Value) -> Vec<u8> {
            let index = self.0.iter().position(|d| d.name == name).unwrap();
            let mut writer = Writer::default();
            self.write(&mut writer, Type::Defined(index), value);
            writer.0
        }

        fn write(&self, writer: &mut Writer, kind: Type, value: &Value) {
            match kind {
                Type::Bool => writer.0.push(value.as_bool().unwrap().into()),
                Type::Float => {
                    writer.float(value.as_f64().unwrap() as f32);
                }
                Type::Text => {
                    writer.text(value.as_str().unwrap());
                }
                Type::Defined(index) => self.write_defined(writer, &self.0[index], value),
                _ => {
                    writer.uint(value.as_u64().unwrap());
                }
            }
        }

        fn write_defined(&self, writer: &mut Writer, definition: &Definition, value: &Value) {
            if definition.kind == Kind::Enum {
                let name = value.as_str().unwrap();
                let field = definition.fields.iter().find(|f| f.name == name);
                writer.uint(field.unwrap_or_else(|| panic!("no {name}")).id);
                return;
            }
            if definition.name == "GUID" {
                for part in value.as_str().unwrap().split(':') {
                    writer.uint(part.parse().unwrap());
                }
                return;
            }
            let guids;
            let mut value = value;
            if definition.name == "GUIDPath" {
                let path: Vec<&str> = value.as_str().unwrap().split(';').collect();
                guids = json!({"guids": path});
                value = &guids;
            }
            let known = |key: &String| definition.fields.iter().any(|f| f.name == *key);
            assert!(value.as_object().unwrap().keys().all(known), "{value}");
            for field in &definition.fields {
                let Some(content) = value.get(&field.name) else {
                    assert!(definition.kind == Kind::Message, "{}", field.name);
                    continue;
                };
                if definition.kind == Kind::Message {
                    writer.uint(field.id);
                }
                if !field.list {
                    self.write(writer, field.kind, content);
                } else if matches!(field.kind, Type::Byte) {
                    let bytes = unhex(content.as_str().unwrap()).unwrap();
                    writer.uint(bytes.len() as u64).0.extend(bytes);
                } else {
                    let list = content.as_array().unwrap();
                    writer.uint(list.len() as u64);
                    for item in list {
                        self.write(writer, field.kind, item);
                    }
                }
            }
            if definition.kind == Kind::Message {
                writer.uint(0);
            }
        }
    }

    const TYPES: &str = "
        Color enum RED GREEN
        GUID struct a:uint b:uint
        GUIDPath message guids:GUID[]
        Item message id:GUID path:GUIDPath color:Color size:float data:byte[] skipped:Item[] big:int64
        ";

    #[test]
    fn values_are_read_and_the_rest_is_skipped() {
        let schema = Schema::read(&schema(TYPES), |_, field| field != "skipped").unwrap();
        let mut data = Writer::default();
        data.uint(1).uint(5).uint(300);
        data.uint(6).uint(1).uint(4).float(9.0).uint(0);
        data.uint(2).uint(1).uint(2).uint(1).uint(2).uint(3).uint(4);
        data.uint(0);
        data.uint(3).uint(1).uint(4).float(-2.5);
        data.uint(5).uint(2).0.extend([0xab, 0x01]);
        data.uint(7).uint(3).uint(0);
        assert_eq!(
            schema.decode("Item", &data.0).unwrap(),
            json!({"id": "5:300", "path": "1:2;3:4", "color": "GREEN", "size": -2.5,
                   "data": "ab01", "big": -2})
        );
        assert_eq!(unhex("ab01"), Some(vec![0xab, 1]));
        assert_eq!(unhex("ab0"), None);
        // Cut anywhere, it is an error and never a panic.
        for length in 0..data.0.len() {
            assert!(schema.decode("Item", &data.0[..length]).is_err());
        }
    }

    #[test]
    fn hostile_data_is_rejected() {
        let schema = Schema::read(&schema(TYPES), |_, _| true).unwrap();
        // A count that the data cannot hold, and an unknown field.
        assert!(schema.decode("Item", &[5, 0xff, 0xff, 0xff, 0x7f]).is_err());
        assert!(schema.decode("Item", &[99, 0]).is_err());
        // Items inside items without end.
        let deep = [6u8, 1].repeat(100_000);
        assert_eq!(schema.decode("Item", &deep), Err(KiwiError::TooLarge));
        assert!(Schema::read(&[200], |_, _| true).is_err());
        assert!(Schema::read(b"\x01T\0\x01\x00", |_, _| true).is_err());
    }
}
