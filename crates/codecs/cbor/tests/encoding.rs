//! What is written, against the examples of RFC 8949 (appendix A) and
//! against `serde_json`, whose data model this is.
#![allow(missing_docs)]

use std::collections::{BTreeMap, HashMap};

use axioval_cbor::{
    Error, Limits, Problem, from_slice, from_slice_exact, join_member, split_member, to_vec,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[test]
fn the_examples_of_the_standard_are_written_as_it_states_them() {
    for (value, expected) in [
        (json!(0), "00"),
        (json!(23), "17"),
        (json!(24), "1818"),
        (json!(100), "1864"),
        (json!(1000), "1903e8"),
        (json!(1_000_000), "1a000f4240"),
        (json!(1_000_000_000_000_u64), "1b000000e8d4a51000"),
        (json!(u64::MAX), "1bffffffffffffffff"),
        (json!(-1), "20"),
        (json!(-100), "3863"),
        (json!(-1000), "3903e7"),
        (json!(0.0), "f90000"),
        (json!(-0.0), "f98000"),
        (json!(1.0), "f93c00"),
        (json!(1.1), "fb3ff199999999999a"),
        (json!(1.5), "f93e00"),
        (json!(65504.0), "f97bff"),
        (json!(100_000.0), "fa47c35000"),
        (json!(3.402_823_466_385_288_6e38), "fa7f7fffff"),
        (json!(1.0e300), "fb7e37e43c8800759c"),
        (json!(5.960_464_477_539_063e-8), "f90001"),
        (json!(0.000_061_035_156_25), "f90400"),
        (json!(-4.0), "f9c400"),
        (json!(-4.1), "fbc010666666666666"),
        (json!(false), "f4"),
        (json!(true), "f5"),
        (json!(null), "f6"),
        (json!(""), "60"),
        (json!("IETF"), "6449455446"),
        (json!("\u{fc}"), "62c3bc"),
        (json!("\u{10151}"), "64f0908591"),
        (json!([]), "80"),
        (json!([1, [2, 3], [4, 5]]), "8301820203820405"),
        (json!({}), "a0"),
        (json!({"a": 1, "b": [2, 3]}), "a26161016162820203"),
    ] {
        let bytes = to_vec(&value).unwrap();
        assert_eq!(hex(&bytes), expected, "{value}");
        assert_eq!(from_slice::<Value>(&bytes).unwrap(), value);
    }
    // Beyond what JSON values hold.
    assert_eq!(hex(&to_vec(&i64::MIN).unwrap()), "3b7fffffffffffffff");
}

/// `value` reads back equal from CBOR, to the same bytes, and has the JSON
/// equivalent `serde_json` gives it.
fn agrees<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T) {
    let bytes = to_vec(value).unwrap();
    let json = serde_json::to_value(value).unwrap();
    assert_eq!(from_slice::<Value>(&bytes).unwrap(), json);
    assert_eq!(to_vec(&json).unwrap(), bytes, "{json}");
    assert_eq!(&from_slice::<T>(&bytes).unwrap(), value);
    assert_eq!(
        &from_slice_exact::<T>(&bytes, Limits::default()).unwrap(),
        value
    );
}

#[derive(Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Name {
    First,
    SecondOne,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
enum External {
    Unit,
    Newtype(Vec<u8>),
    Tuple(i8, f64),
    Struct { zeta: u8, a: Option<bool> },
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
enum Internal {
    Number { value: f64 },
    Nested { inner: Vec<Internal> },
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value")]
enum Adjacent {
    Null,
    Integer(i64),
    List(Vec<Adjacent>),
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum Untagged {
    Integer(i64),
    Decimal(f64),
    Text(String),
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Extra {
    longer_name: u32,
    b: (),
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Flat {
    zz: u8,
    #[serde(flatten)]
    extra: Extra,
    #[serde(skip_serializing_if = "Option::is_none")]
    absent: Option<u8>,
}

#[test]
fn every_shape_serde_has_is_the_one_json_has() {
    agrees(&(External::Unit, External::Newtype(vec![0, 255])));
    agrees(&vec![
        External::Tuple(-128, 0.1),
        External::Struct { zeta: 1, a: None },
        External::Struct {
            zeta: 1,
            a: Some(true),
        },
    ]);
    agrees(&Internal::Nested {
        inner: vec![
            Internal::Number { value: 2.0 },
            Internal::Nested { inner: vec![] },
        ],
    });
    agrees(&Adjacent::List(vec![
        Adjacent::Null,
        Adjacent::Integer(i64::MIN),
        Adjacent::Integer(i64::MAX),
    ]));
    // An integer stays apart from a floating value of its amount.
    agrees(&vec![
        Untagged::Integer(1),
        Untagged::Decimal(1.0),
        Untagged::Text("1".into()),
    ]);
    agrees(&Flat {
        zz: 1,
        extra: Extra {
            longer_name: 70_000,
            b: (),
        },
        absent: None,
    });
    agrees(&BTreeMap::from([
        (-10i32, 'a'),
        (9, 'b'),
        (100, '\u{1f600}'),
    ]));
    agrees(&BTreeMap::from([(true, 1u8), (false, 2)]));
    agrees(&HashMap::from([
        (Name::First, 1.5f32),
        (Name::SecondOne, 0.1),
    ]));
}

#[test]
fn members_are_in_the_order_of_their_encoded_keys() {
    // Shorter keys first: a key's head states its length.
    let bytes = to_vec(&json!({"aaa": 1, "b": 2, "zz": 3, "a": 4})).unwrap();
    assert_eq!(
        hex(&bytes),
        "a461610461620262 7a7a0363616161 01".replace(' ', "")
    );
}

#[test]
fn every_double_survives_bit_for_bit() {
    // A deterministic walk over bit patterns (xorshift), and the edges.
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let walk = (0..200_000).map(|_| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        // A third each: any bits, few mantissa bits, one single's bits.
        match state % 3 {
            0 => state,
            1 => state & 0xffff_fc00_0000_0000,
            _ => state & 0xffff_ffff_e000_0000,
        }
    });
    let edges = [
        0,
        1,
        f64::MIN_POSITIVE.to_bits(),
        f64::MAX.to_bits(),
        f64::EPSILON.to_bits(),
        (-0.0f64).to_bits(),
        f64::from(f32::MIN_POSITIVE).to_bits(),
        f64::from(f32::MAX).to_bits(),
        0.1f64.to_bits(),
        9_007_199_254_740_993.0f64.to_bits(),
    ];
    for bits in edges.into_iter().chain(walk) {
        let value = f64::from_bits(bits);
        if !value.is_finite() {
            assert_eq!(to_vec(&value).unwrap_err().problem, Problem::NotFinite);
            continue;
        }
        let bytes = to_vec(&value).unwrap();
        assert_eq!(from_slice::<f64>(&bytes).unwrap().to_bits(), bits);
    }
}

#[test]
fn integers_are_exact_to_the_ends_of_the_range_and_refused_beyond() {
    for value in [
        i128::from(i64::MIN),
        -(1 << 53) - 1,
        (1 << 53) + 1,
        i128::from(i64::MAX) + 1,
        i128::from(u64::MAX),
    ] {
        assert_eq!(from_slice::<i128>(&to_vec(&value).unwrap()).unwrap(), value);
    }
    for value in [i128::from(i64::MIN) - 1, i128::from(u64::MAX) + 1] {
        assert_eq!(to_vec(&value).unwrap_err().problem, Problem::IntegerRange);
    }
}

#[test]
fn what_json_could_not_hold_is_not_written() {
    assert_eq!(
        to_vec(&BTreeMap::from([(vec![1], 1)])).unwrap_err().problem,
        Problem::KeyNotText
    );
    let twice = serde_test_twice();
    assert_eq!(twice.problem, Problem::DuplicateKey("a".into()));
    let mut deep = json!(0);
    for _ in 0..128 {
        deep = json!([deep]);
    }
    let bytes = to_vec(&deep).unwrap();
    assert_eq!(from_slice::<Value>(&bytes).unwrap(), deep);
    assert_eq!(
        to_vec(&json!([deep])).unwrap_err().problem,
        Problem::TooDeep(128)
    );
}

/// A flattened map stating a member the struct has too.
fn serde_test_twice() -> Error {
    #[derive(Serialize)]
    struct Twice {
        a: u8,
        #[serde(flatten)]
        rest: BTreeMap<String, u8>,
    }
    to_vec(&Twice {
        a: 1,
        rest: BTreeMap::from([("a".into(), 2)]),
    })
    .unwrap_err()
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Older {
    a: u8,
    #[serde(default)]
    list: Vec<Item>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Item {
    #[serde(default)]
    x: f64,
}

#[test]
fn a_member_the_type_does_not_keep_is_refused_by_its_path() {
    let exact = |value: Value| {
        from_slice_exact::<Older>(&to_vec(&value).unwrap(), Limits::default())
            .map_err(|error| error.problem)
    };
    let lost = |path: &str| Err(Problem::NotKept(path.into()));
    // A default left out is no loss.
    assert_eq!(exact(json!({"a": 1})), Ok(Older { a: 1, list: vec![] }));
    assert!(exact(json!({"a": 1, "list": [{}, {"x": 1.5}]})).is_ok());
    assert_eq!(exact(json!({"a": 1, "new": 2})), lost("$.new"));
    assert_eq!(exact(json!({"0": 1, "a": 1})), lost("$.0"));
    assert_eq!(
        exact(json!({"a": 1, "list": [{}, {"y": null}]})),
        lost("$.list[1].y")
    );
    // An integer read as a floating value would come back as one.
    assert_eq!(
        exact(json!({"a": 1, "list": [{"x": 1}]})),
        lost("$.list[0].x")
    );
    // Without the check, `serde` drops what it does not know.
    let bytes = to_vec(&json!({"a": 1, "new": 2})).unwrap();
    assert!(from_slice::<Older>(&bytes).is_ok());
}

#[test]
fn a_member_taken_out_of_a_map_goes_back_into_its_place() {
    let limits = Limits::default();
    let value = json!({"a": [1], "bb": {"x": 2.0}, "report": "r", "zz": null});
    let bytes = to_vec(&value).unwrap();
    for name in ["a", "bb", "report", "zz"] {
        let (rest, member) = split_member(&bytes, name, limits).unwrap().unwrap();
        assert_eq!(from_slice::<Value>(member).unwrap(), value[name]);
        let mut without = value.clone();
        without.as_object_mut().unwrap().remove(name);
        assert_eq!(rest, to_vec(&without).unwrap());
        assert_eq!(join_member(&rest, name, member, limits).unwrap(), bytes);
        assert_eq!(
            join_member(&bytes, name, member, limits)
                .unwrap_err()
                .problem,
            Problem::DuplicateKey(name.into())
        );
    }
    assert_eq!(split_member(&bytes, "c", limits).unwrap(), None);
    assert_eq!(split_member(&[0x01], "c", limits).unwrap(), None);
    // The empty map, and a head that grows.
    assert_eq!(
        join_member(&[0xa0], "a", &[1], limits).unwrap(),
        to_vec(&json!({"a": 1})).unwrap()
    );
    let many: BTreeMap<String, u8> = (0..24).map(|n| (format!("k{n:02}"), n)).collect();
    let bytes = to_vec(&many).unwrap();
    let (rest, member) = split_member(&bytes, "k11", limits).unwrap().unwrap();
    assert_eq!(rest.len(), bytes.len() - 1 - 4 - 1);
    assert_eq!(join_member(&rest, "k11", member, limits).unwrap(), bytes);
}
