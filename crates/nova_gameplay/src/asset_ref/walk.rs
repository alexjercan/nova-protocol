//! A serializer that visits every field of a record and writes nothing.
//!
//! Only the visit matters: an [`AssetRef`](super::AssetRef) reports its path
//! as it serializes. A carved rock's record holds a hundred thousand numbers,
//! and formatting them as text to throw away held a frame for a second.

use std::fmt::{self, Display};

use serde::ser::{
    Error, Serialize, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant,
    SerializeTuple, SerializeTupleStruct, SerializeTupleVariant, Serializer,
};

/// See the module docs.
#[derive(Clone, Copy)]
pub(super) struct Walk;

/// Why a record refused to serialize, in its own words.
#[derive(Debug)]
pub struct WalkFault(String);

impl Display for WalkFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WalkFault {}

impl Error for WalkFault {
    fn custom<T: Display>(fault: T) -> Self {
        Self(fault.to_string())
    }
}

/// A value with nothing inside it.
macro_rules! leaves {
    ($($method:ident($value:ty)),* $(,)?) => {
        $(fn $method(self, _: $value) -> Result<(), WalkFault> {
            Ok(())
        })*
    };
}

impl Serializer for Walk {
    type Ok = ();
    type Error = WalkFault;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    leaves!(
        serialize_bool(bool),
        serialize_i8(i8),
        serialize_i16(i16),
        serialize_i32(i32),
        serialize_i64(i64),
        serialize_i128(i128),
        serialize_u8(u8),
        serialize_u16(u16),
        serialize_u32(u32),
        serialize_u64(u64),
        serialize_u128(u128),
        serialize_f32(f32),
        serialize_f64(f64),
        serialize_char(char),
        serialize_str(&str),
        serialize_bytes(&[u8]),
        serialize_unit_struct(&'static str),
    );

    fn collect_str<T: ?Sized + Display>(self, _: &T) -> Result<(), WalkFault> {
        Ok(())
    }

    fn serialize_none(self) -> Result<(), WalkFault> {
        Ok(())
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), WalkFault> {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), WalkFault> {
        Ok(())
    }

    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<(), WalkFault> {
        Ok(())
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<(), WalkFault> {
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        value: &T,
    ) -> Result<(), WalkFault> {
        value.serialize(self)
    }

    fn serialize_seq(self, _: Option<usize>) -> Result<Self, WalkFault> {
        Ok(self)
    }

    fn serialize_tuple(self, _: usize) -> Result<Self, WalkFault> {
        Ok(self)
    }

    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, WalkFault> {
        Ok(self)
    }

    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self, WalkFault> {
        Ok(self)
    }

    fn serialize_map(self, _: Option<usize>) -> Result<Self, WalkFault> {
        Ok(self)
    }

    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self, WalkFault> {
        Ok(self)
    }

    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self, WalkFault> {
        Ok(self)
    }
}

/// A list whose every item is walked.
macro_rules! lists {
    ($($list:ident::$method:ident),* $(,)?) => {
        $(impl $list for Walk {
            type Ok = ();
            type Error = WalkFault;

            fn $method<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), WalkFault> {
                value.serialize(*self)
            }

            fn end(self) -> Result<(), WalkFault> {
                Ok(())
            }
        })*
    };
}

lists!(
    SerializeSeq::serialize_element,
    SerializeTuple::serialize_element,
    SerializeTupleStruct::serialize_field,
    SerializeTupleVariant::serialize_field,
);

/// A struct whose every field is walked.
macro_rules! structs {
    ($($shape:ident),* $(,)?) => {
        $(impl $shape for Walk {
            type Ok = ();
            type Error = WalkFault;

            fn serialize_field<T: ?Sized + Serialize>(
                &mut self,
                _: &'static str,
                value: &T,
            ) -> Result<(), WalkFault> {
                value.serialize(*self)
            }

            fn end(self) -> Result<(), WalkFault> {
                Ok(())
            }
        })*
    };
}

structs!(SerializeStruct, SerializeStructVariant);

impl SerializeMap for Walk {
    type Ok = ();
    type Error = WalkFault;

    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), WalkFault> {
        key.serialize(*self)
    }

    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), WalkFault> {
        value.serialize(*self)
    }

    fn end(self) -> Result<(), WalkFault> {
        Ok(())
    }
}
