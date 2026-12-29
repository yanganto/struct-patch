#![allow(dead_code)]
//! A catalyst can extend a group of the substrate, at each level.
//!
//! A field of the catalyst with `#[complex(conformation = ...)]` has the name of a field of the
//! substrate. The complex has one field with that name, and its type is the nested complex.
use serde::{Deserialize, Serialize};
use struct_patch::Catalyst;
use substrate::{Config, Connect, Log, Server, Tls};

#[derive(Default, Catalyst)]
#[catalyst(bind = Config)]
#[complex(name = "ExtendedConfig")]
#[complex(attribute(derive(Clone, Debug, PartialEq, Deserialize, Serialize)))]
pub struct ExtraConfig {
    #[complex(conformation = ExtendedLog)]
    pub log: ExtraLog,
    #[complex(conformation = ExtendedConnect)]
    pub connect: ExtraConnect,
    pub extra_name: String,
}

#[derive(Default, Catalyst)]
#[catalyst(bind = Log)]
#[complex(name = "ExtendedLog")]
#[complex(attribute(derive(Clone, Debug, PartialEq, Deserialize, Serialize)))]
pub struct ExtraLog {
    pub format: String,
}

#[derive(Default, Catalyst)]
#[catalyst(bind = Connect)]
#[complex(name = "ExtendedConnect")]
#[complex(attribute(derive(Clone, Debug, PartialEq, Deserialize, Serialize)))]
pub struct ExtraConnect {
    /// In complex the field will be this conformation
    #[complex(conformation = ExtendedTls)]
    pub tls: ExtraTls,
    /// In complex the field will be this conformation
    #[complex(conformation = Vec<ExtendedServer>)]
    pub servers: Vec<ExtraServer>,
    pub timeout: u8,
}

#[derive(Default, Catalyst)]
#[catalyst(bind = Tls)]
#[complex(name = "ExtendedTls")]
#[complex(attribute(derive(Clone, Debug, PartialEq, Deserialize, Serialize)))]
pub struct ExtraTls {
    pub pin: Option<String>,
}

#[derive(Default, Catalyst)]
#[catalyst(bind = Server)]
#[complex(name = "ExtendedServer")]
#[complex(attribute(derive(Clone, Debug, PartialEq, Deserialize, Serialize)))]
pub struct ExtraServer {
    pub weight: u8,
}

#[cfg(test)]
mod tests {
    use super::*;
    use struct_patch::Complex;

    const TOML: &str = r#"name = "n"
extra_name = "e"

[log]
level = "info"
format = "json"

[connect]
retry = 3
timeout = 9

[connect.tls]
verify = true
pin = "p"

[[connect.servers]]
address = "a"
weight = 1

[[connect.servers]]
address = "b"
weight = 2
"#;

    fn substrate() -> Config {
        Config {
            name: "n".to_string(),
            log: Log {
                level: "info".to_string(),
            },
            connect: Connect {
                retry: 3,
                tls: Tls { verify: true },
                servers: vec![
                    Server {
                        address: "a".to_string(),
                    },
                    Server {
                        address: "b".to_string(),
                    },
                ],
            },
        }
    }

    #[test]
    fn nested_complex_has_one_field_for_each_group() {
        let complex: ExtendedConfig = toml::from_str(TOML).unwrap();
        assert_eq!(complex.log.level, "info");
        assert_eq!(complex.log.format, "json");
        assert_eq!(complex.connect.tls.pin.as_deref(), Some("p"));
        assert_eq!(complex.connect.servers[1].weight, 2);

        let again: ExtendedConfig = toml::from_str(&toml::to_string(&complex).unwrap()).unwrap();
        assert_eq!(again, complex);
    }

    #[test]
    fn nested_decouple_and_bind_work() {
        let complex: ExtendedConfig = toml::from_str(TOML).unwrap();
        let (catalyst, ligand) = complex.clone().decouple();

        assert_eq!(ligand, substrate());
        assert_eq!(catalyst.extra_name, "e");
        assert_eq!(catalyst.log.format, "json");
        assert_eq!(catalyst.connect.timeout, 9);
        assert_eq!(catalyst.connect.tls.pin.as_deref(), Some("p"));
        assert_eq!(
            catalyst
                .connect
                .servers
                .iter()
                .map(|s| s.weight)
                .collect::<Vec<_>>(),
            [1, 2]
        );

        assert_eq!(catalyst.bind(ligand), complex);
    }

    #[test]
    #[should_panic(expected = "one catalyst for each substrate")]
    fn nested_vec_bind_needs_one_catalyst_for_each_substrate() {
        let _ = ExtraConfig::default().bind(substrate());
    }
}
