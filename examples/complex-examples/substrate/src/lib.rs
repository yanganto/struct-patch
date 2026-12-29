#![allow(unused)]
use serde::{Deserialize, Serialize};
use struct_patch::Substrate;

// TODO verify no rename on a struct using Substrate
#[derive(Deserialize, Default, Substrate)]
pub struct Base {
    #[serde(default)]
    pub field_bool: bool,
    pub field_string: String,
    pub field_option: Option<usize>,
    private_number: u8,
    pub filed_numbers: PhoneNumber,
}

#[derive(Debug, Deserialize, Serialize, Default)]
pub struct PhoneNumber {
    country_code: u8,
    local_numbers: String,
}

/// A config with groups. A downstream crate extends the groups, see the `nested` module of the catalyst example.
#[derive(Clone, Debug, PartialEq, Default, Deserialize, Serialize, Substrate)]
pub struct Config {
    pub name: String,
    pub log: Log,
    pub connect: Connect,
}

#[derive(Clone, Debug, PartialEq, Default, Deserialize, Serialize, Substrate)]
pub struct Log {
    pub level: String,
}

#[derive(Clone, Debug, PartialEq, Default, Deserialize, Serialize, Substrate)]
pub struct Connect {
    pub retry: u8,
    pub tls: Tls,
    pub servers: Vec<Server>,
}

#[derive(Clone, Debug, PartialEq, Default, Deserialize, Serialize, Substrate)]
pub struct Tls {
    pub verify: bool,
}

#[derive(Clone, Debug, PartialEq, Default, Deserialize, Serialize, Substrate)]
pub struct Server {
    pub address: String,
}

impl Base {
    pub fn has_bool(&self) -> bool {
        self.field_bool
    }

    pub fn get_private_number(&self) -> u8 {
        self.private_number
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expose_works() {
        assert_eq!(
            Base::expose_content(),
            r#"{"named":[{"attrs":[{"style":"outer","meta":{"list":{"path":{"segments":[{"ident":"serde"}]},"delimiter":"paren","tokens":[{"ident":"default"}]}}}],"vis":"pub","ident":"field_bool","colon_token":true,"ty":{"path":{"segments":[{"ident":"bool"}]}}},{"vis":"pub","ident":"field_string","colon_token":true,"ty":{"path":{"segments":[{"ident":"String"}]}}},{"vis":"pub","ident":"field_option","colon_token":true,"ty":{"path":{"segments":[{"ident":"Option","arguments":{"angle_bracketed":{"args":[{"type":{"path":{"segments":[{"ident":"usize"}]}}}]}}}]}}},{"ident":"private_number","colon_token":true,"ty":{"path":{"segments":[{"ident":"u8"}]}}},{"vis":"pub","ident":"filed_numbers","colon_token":true,"ty":{"path":{"segments":[{"ident":"PhoneNumber"}]}}}]}"#
        );

        let _fields: syn::Fields = syn_serde::json::from_str(&Base::expose_content()).unwrap();
    }

    #[test]
    fn substrate_new_works() {
        let b = Base::__substrate_new(
            true,
            "test".to_string(),
            Some(100),
            7u8,
            PhoneNumber::default(),
        );
        assert_eq!(b.field_bool, true);
        assert_eq!(b.field_string, "test");
        assert_eq!(b.field_option, Some(100));
        assert_eq!(b.get_private_number(), 7);
    }

    #[test]
    fn substrate_unpack_works() {
        let b = Base::__substrate_new(
            true,
            "test".to_string(),
            Some(100),
            7u8,
            PhoneNumber::default(),
        );
        let (field_bool, field_string, field_option, private_number, _filed_numbers) = b.__substrate_unpack();

        assert_eq!(field_bool, true);
        assert_eq!(field_string, "test");
        assert_eq!(field_option, Some(100));
        assert_eq!(private_number, 7);
    }
}
