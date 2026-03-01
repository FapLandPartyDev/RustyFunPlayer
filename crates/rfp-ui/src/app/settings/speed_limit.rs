use serde::{Deserialize, Deserializer, Serializer};

pub(super) fn serialize<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    if *value == f64::INFINITY {
        serializer.serialize_str("Infinity")
    } else {
        serializer.serialize_f64(*value)
    }
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(data: D) -> Result<f64, D::Error> {
    #[derive(Deserialize)]
    enum Symbol {
        Infinity,
    }

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Number(f64),
        Symbol(Symbol),
    }

    Ok(match Value::deserialize(data)? {
        Value::Number(value) => value,
        Value::Symbol(Symbol::Infinity) => f64::INFINITY,
    })
}

#[cfg(test)]
mod tests {
    use super::super::MotionSettings;

    #[test]
    fn an_unlimited_speed_round_trips_without_changing_numeric_profiles()
    -> Result<(), Box<dyn std::error::Error>> {
        for (raw, expected) in [
            (r#"{"speed_limit":"Infinity"}"#, f64::INFINITY),
            (r#"{"speed_limit":-0.0}"#, -0.0),
            (r#"{"speed_limit":0.375}"#, 0.375),
            ("{}", 10.0),
        ] {
            let settings: MotionSettings = serde_json::from_str(raw)?;
            assert_eq!(settings.speed_limit.to_bits(), expected.to_bits());
            settings.validate("L0".parse()?)?;
            let restored: MotionSettings = serde_json::from_slice(&serde_json::to_vec(&settings)?)?;
            assert_eq!(restored.speed_limit.to_bits(), expected.to_bits());
        }
        assert!(serde_json::from_str::<MotionSettings>(r#"{"speed_limit":"-Infinity"}"#).is_err());
        assert!(serde_json::from_str::<MotionSettings>(r#"{"speed_limit":null}"#).is_err());
        Ok(())
    }
}
