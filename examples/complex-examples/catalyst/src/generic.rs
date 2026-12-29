//! A catalyst can carry its own type parameters.
//!
//! The parameters stay in the catalyst crate: they appear in the catalyst's own extra
//! fields, and the complex gets the same parameters. The substrate stays concrete, so
//! nothing has to cross the crate boundary as a type parameter.
use serde::{Deserialize, Serialize};
use struct_patch::Catalyst;
use substrate::{Base, PhoneNumber};

/// One type parameter, bounded in the parameter list
#[derive(Default, Catalyst)]
#[catalyst(bind = Base)]
#[complex(name = "GenericCpx")]
#[complex(attribute(derive(Debug, Deserialize, Serialize)))]
#[allow(dead_code)]
pub struct GenericCatalyst<T: Default> {
    pub extra: T,
}

/// Two type parameters, bounded in a `where` clause
#[derive(Default, Catalyst)]
#[catalyst(bind = Base)]
#[complex(name = "PairCpx")]
#[allow(dead_code)]
pub struct PairCatalyst<L, R>
where
    L: Default,
    R: Default,
{
    pub left: L,
    pub right: R,
}

#[cfg(test)]
mod tests {
    use super::*;
    use struct_patch::Complex;

    #[test]
    fn generic_catalyst_round_trip() {
        let complex: GenericCpx<u8> = GenericCatalyst { extra: 42u8 }.bind(Base::default());
        assert_eq!(complex.extra, 42);
        assert_eq!(complex.field_string, "");

        let (catalyst, substrate) = complex.decouple();
        assert_eq!(catalyst.extra, 42);
        assert_eq!(substrate.field_string, "");
    }

    #[test]
    fn the_same_catalyst_at_another_type() {
        let complex: GenericCpx<String> = GenericCatalyst {
            extra: "hi".to_string(),
        }
        .bind(Base::default());
        assert_eq!(complex.extra, "hi");
        assert_eq!(complex.decouple().0.extra, "hi");
    }

    #[test]
    fn where_clause_is_carried_to_the_impls() {
        let complex: PairCpx<u8, bool> = PairCatalyst {
            left: 7u8,
            right: true,
        }
        .bind(Base::default());
        assert_eq!((complex.left, complex.right), (7, true));

        let (catalyst, _substrate) = complex.decouple();
        assert_eq!((catalyst.left, catalyst.right), (7, true));
    }
}
