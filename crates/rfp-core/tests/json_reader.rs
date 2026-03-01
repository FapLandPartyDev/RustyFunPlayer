//! Stateful witnesses from the untouched JSON.NET13.0.3 source. Runtime dates
//! and configured serializer recovery have separate acceptance requirements.

use std::{
    error::Error,
    io::{self, Read},
};

use rfp_core::{
    script::{
        json_reader::{DateParser, ReadError, Reader, Value},
        json_state::{ReaderState, State, Token},
        text_reader::TextReader,
    },
    text::ClrString,
};

#[derive(Debug)]
struct NoDates;
impl DateParser for NoDates {
    type Date = ();
    type Error = std::convert::Infallible;
    fn parse(&mut self, _: &ClrString, _: usize) -> Result<Option<()>, Self::Error> {
        Ok(None)
    }
}

fn reader(text: &str) -> Reader<TextReader<&[u8]>, NoDates> {
    Reader::new(
        TextReader::new(text.as_bytes()),
        ReaderState::default(),
        NoDates,
    )
}

#[test]
fn shipped_json_dependency_rejects_empty_constructor_before_publication()
-> Result<(), Box<dyn Error>> {
    let mut stream = reader("[7,new ()]");
    assert!(stream.read()?);
    assert!(stream.read()?);
    let failure = stream
        .read()
        .err()
        .ok_or("expected empty constructor failure")?;
    assert!(matches!(failure.kind(), ReadError::EmptyConstructor));
    assert_eq!(stream.state().token(), Token::Integer);
    assert_eq!(stream.value(), &Value::Integer(7));
    assert_eq!(stream.state().state(), State::Array);
    assert_eq!(stream.state().index(), 0);
    assert_eq!(stream.buffer().position(), 7);
    Ok(())
}

#[test]
fn typed_keyword_strings_share_constants_but_input_spellings_keep_their_identity()
-> Result<(), Box<dyn Error>> {
    for keyword in ["true", "false", "NaN", "Infinity", "-Infinity"] {
        let input = format!("[{keyword},{keyword},'{keyword}','{keyword}']");
        let mut stream = reader(&input);
        assert!(stream.read()?);
        let first = stream.read_as_string()?.ok_or("first keyword")?;
        let second = stream.read_as_string()?.ok_or("second keyword")?;
        let quoted = stream.read_as_string()?.ok_or("quoted keyword")?;
        let another_quoted = stream.read_as_string()?.ok_or("second quoted keyword")?;
        assert_eq!(first, quoted);
        assert!(first.ptr_eq(&second), "{keyword}");
        assert!(!first.ptr_eq(&quoted), "{keyword}");
        assert!(!quoted.ptr_eq(&another_quoted), "{keyword}");
        let mut separate_reader = reader(keyword);
        assert!(first.ptr_eq(&separate_reader.read_as_string()?.ok_or("separate reader")?));
    }
    let mut stream = reader("[123,123]");
    assert!(stream.read()?);
    let first = stream.read_as_string()?.ok_or("first number")?;
    let second = stream.read_as_string()?.ok_or("second number")?;
    assert_eq!(first, second);
    assert!(!first.ptr_eq(&second));
    Ok(())
}

#[test]
fn comma_eof_retains_the_previous_token_but_post_value_eof_clears_it() -> Result<(), Box<dyn Error>>
{
    let mut incomplete = reader("[{},");
    for token in [Token::StartArray, Token::StartObject, Token::EndObject] {
        assert!(incomplete.read()?);
        assert_eq!(incomplete.state().token(), token);
    }
    for _ in 0..2 {
        assert!(!incomplete.read()?);
        assert_eq!(incomplete.state().token(), Token::EndObject);
        assert_eq!(incomplete.state().state(), State::Array);
    }
    let mut post_value = reader("[{}");
    for _ in 0..3 {
        assert!(post_value.read()?);
    }
    assert!(!post_value.read()?);
    assert_eq!(post_value.state().token(), Token::None);
    assert_eq!(post_value.state().state(), State::Finished);
    Ok(())
}

#[test]
fn conversion_failure_publishes_undefined_and_recovery_can_read_the_next_item()
-> Result<(), Box<dyn Error>> {
    let mut stream = reader("[1.2.3,4]");
    assert!(stream.read()?);
    let failure = stream.read().err().ok_or("expected number failure")?;
    assert!(matches!(failure.kind(), ReadError::Number));
    assert_eq!(stream.state().token(), Token::Undefined);
    assert_eq!(stream.state().index(), 0);
    assert_eq!(stream.state().state(), State::PostValue);
    assert!(stream.read()?);
    assert_eq!(stream.state().index(), 1);
    assert_eq!(stream.value(), &Value::Integer(4));
    Ok(())
}

#[test]
fn scan_failure_does_not_publish_or_advance_the_parent_array_index() -> Result<(), Box<dyn Error>> {
    let mut stream = reader("[1q,4]");
    assert!(stream.read()?);
    let failure = stream.read().err().ok_or("expected scan failure")?;
    assert!(matches!(failure.kind(), ReadError::NumberScan(_)));
    assert_eq!(stream.state().token(), Token::StartArray);
    assert_eq!(stream.state().index(), -1);
    assert_eq!(stream.buffer().position(), 2);
    let failure = stream.read().err().ok_or("expected character failure")?;
    assert!(matches!(
        failure.kind(),
        ReadError::Character { unit: 113, .. }
    ));
    assert_eq!(stream.buffer().position(), 2);
    Ok(())
}

#[test]
fn comments_keep_the_container_index_and_unmatched_closers_publish_before_failure()
-> Result<(), Box<dyn Error>> {
    let mut stream = reader("[1/*x*/,2]");
    for _ in 0..3 {
        assert!(stream.read()?);
    }
    assert_eq!(stream.state().token(), Token::Comment);
    assert_eq!(stream.state().index(), 0);
    assert_eq!(stream.state().state(), State::PostValue);
    assert_eq!(stream.value(), &Value::Text(ClrString::from("x")));
    assert!(stream.read()?);
    assert_eq!(stream.value(), &Value::Integer(2));
    let mut mismatched = reader("{a:1]");
    for _ in 0..3 {
        assert!(mismatched.read()?);
    }
    let failure = mismatched
        .read()
        .err()
        .ok_or("expected container failure")?;
    assert!(matches!(failure.kind(), ReadError::State(_)));
    assert_eq!(mismatched.state().token(), Token::EndArray);
    assert_eq!(mismatched.buffer().position(), 5);
    assert_eq!(mismatched.state().depth(), 0);
    Ok(())
}

#[test]
fn long_negative_zero_is_a_big_integer_and_positive_zero_keeps_radix_rules()
-> Result<(), Box<dyn Error>> {
    let text = format!("[-{},{}]", "0".repeat(20), "0".repeat(20));
    let mut stream = reader(&text);
    assert!(stream.read()?);
    assert!(stream.read()?);
    assert_eq!(stream.value(), &Value::BigInteger(ClrString::from("0")));
    assert!(stream.read()?);
    assert_eq!(stream.value(), &Value::Integer(0));
    Ok(())
}

#[test]
fn input_errors_remain_io_even_during_quoted_string_scanning() -> Result<(), Box<dyn Error>> {
    struct Broken {
        first: bool,
    }
    impl Read for Broken {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            if self.first {
                self.first = false;
                output[..2].copy_from_slice(b"\"a");
                Ok(2)
            } else {
                Err(io::Error::other("fixture I/O failure"))
            }
        }
    }
    let mut stream = Reader::new(
        TextReader::new(Broken { first: true }),
        ReaderState::default(),
        NoDates,
    );
    assert!(matches!(stream.read(), Err(ReadError::Input(_))));
    assert_eq!(stream.state().token(), Token::None);
    Ok(())
}

#[test]
fn typed_reads_keep_numeric_spelling_and_distinguish_empty_string_from_missing_token()
-> Result<(), Box<dyn Error>> {
    let mut stream = reader("[1.00e+01,true,\"3\",\"\",NaN,-0,001]");
    assert!(stream.read()?);
    assert_eq!(stream.read_as_string()?, Some(ClrString::from("1.00e+01")));
    assert_eq!(stream.read_as_string()?, Some(ClrString::from("true")));
    assert_eq!(
        stream.read_as_double()?.map(f64::to_bits),
        Some(3.0_f64.to_bits())
    );
    assert!(stream.read_as_double()?.is_none());
    assert_eq!(stream.state().token(), Token::Null);
    assert_eq!(stream.read_as_string()?, Some(ClrString::from("NaN")));
    assert_eq!(
        stream.read_as_double()?.map(f64::to_bits),
        Some((-0.0_f64).to_bits())
    );
    assert_eq!(stream.read_as_string()?, Some(ClrString::from("001")));
    assert!(stream.read_as_double()?.is_none());
    assert_eq!(stream.state().token(), Token::EndArray);
    Ok(())
}

#[test]
fn typed_comma_failure_captures_location_before_rewinding_for_recovery()
-> Result<(), Box<dyn Error>> {
    let mut stream = reader("[,1]");
    assert!(stream.read()?);
    let error = stream
        .read_as_double()
        .err()
        .ok_or("expected comma failure")?;
    assert!(matches!(
        error.kind(),
        ReadError::Character { unit: 44, .. }
    ));
    let location = error
        .location()
        .ok_or("missing original exception location")?;
    assert_eq!(location.column, 2);
    assert_eq!(location.path, ClrString::from("[0]"));
    assert_eq!(stream.buffer().position(), 1);
    assert_eq!(stream.state().token(), Token::Undefined);
    assert!(stream.read()?);
    assert_eq!(stream.value(), &Value::Integer(1));
    assert_eq!(stream.state().index(), 1);
    Ok(())
}

#[test]
fn typed_finished_whitespace_can_return_null_while_retaining_the_previous_token()
-> Result<(), Box<dyn Error>> {
    let mut stream = reader("1  ");
    assert_eq!(stream.read_as_double()?, Some(1.0));
    assert!(stream.read_as_double()?.is_none());
    assert_eq!(stream.state().token(), Token::Float);
    assert_eq!(stream.value(), &Value::Float(1.0));
    assert!(stream.read_as_double()?.is_none());
    assert_eq!(stream.state().token(), Token::None);
    Ok(())
}

#[test]
fn a_failing_date_boundary_preserves_the_previous_value_after_post_value_transition()
-> Result<(), Box<dyn Error>> {
    #[derive(Debug)]
    struct FailingDate;
    impl DateParser for FailingDate {
        type Date = ();
        type Error = io::Error;
        fn parse(&mut self, _: &ClrString, _: usize) -> Result<Option<()>, io::Error> {
            Err(io::Error::other("date conversion fixture"))
        }
    }
    let mut stream = Reader::new(
        TextReader::new(b"[7,\"bad date\"]".as_slice()),
        ReaderState::default(),
        FailingDate,
    );
    assert!(stream.read()?);
    assert!(stream.read()?);
    assert!(matches!(stream.read(), Err(ReadError::Date(_))));
    assert_eq!(stream.state().token(), Token::Integer);
    assert_eq!(stream.value(), &Value::Integer(7));
    assert_eq!(stream.state().state(), State::PostValue);
    assert_eq!(stream.state().index(), 1);
    assert_eq!(stream.quote(), 0);
    Ok(())
}

#[test]
fn date_policy_receives_original_reference_position_and_typed_strings_bypass_it()
-> Result<(), Box<dyn Error>> {
    use std::{cell::RefCell, rc::Rc};

    #[derive(Debug)]
    struct RecordingDates(Rc<RefCell<Vec<usize>>>);
    impl DateParser for RecordingDates {
        type Date = ();
        type Error = std::convert::Infallible;
        fn parse(&mut self, _: &ClrString, start: usize) -> Result<Option<()>, Self::Error> {
            self.0.borrow_mut().push(start);
            Ok(None)
        }
    }
    let positions = Rc::new(RefCell::new(Vec::new()));
    let mut stream = Reader::new(
        TextReader::new(b"['plain',\"es\\\\caped\",\"typed\"]".as_slice()),
        ReaderState::default(),
        RecordingDates(positions.clone()),
    );
    for _ in 0..3 {
        assert!(stream.read()?);
    }
    assert_eq!(&*positions.borrow(), &[2, 0]);
    assert_eq!(stream.read_as_string()?, Some(ClrString::from("typed")));
    assert_eq!(&*positions.borrow(), &[2, 0]);
    Ok(())
}

#[test]
fn constructor_keyword_separators_follow_state_after_a_failed_container_close()
-> Result<(), Box<dyn Error>> {
    let mut constructor_state = reader("new X(]true)");
    assert!(constructor_state.read()?);
    assert!(constructor_state.read().is_err());
    assert_eq!(constructor_state.state().state(), State::ConstructorStart);
    assert!(constructor_state.state().container().is_none());
    assert!(constructor_state.read()?);
    assert_eq!(constructor_state.value(), &Value::Boolean(true));

    let mut array_state = reader("new X([)true)");
    for _ in 0..2 {
        assert!(array_state.read()?);
    }
    assert!(array_state.read().is_err());
    assert_eq!(array_state.state().state(), State::ArrayStart);
    assert!(array_state.read().is_err());
    assert_eq!(array_state.state().token(), Token::EndConstructor);
    Ok(())
}

#[test]
fn trace_mirrors_false_reads_and_can_fail_on_the_second_stale_end_object()
-> Result<(), Box<dyn Error>> {
    use rfp_core::script::json_trace::TraceError;
    let mut stream = reader("{actions:[{},").with_trace_state();
    for _ in 0..5 {
        assert!(stream.read()?);
    }
    assert!(!stream.read()?);
    assert_eq!(stream.state().token(), Token::EndObject);
    assert_eq!(stream.trace_state().ok_or("missing trace state")?.top(), 0);
    assert!(matches!(
        stream.read(),
        Err(ReadError::Trace(TraceError::NoClose { .. }))
    ));
    assert_eq!(stream.state().token(), Token::EndObject);
    Ok(())
}

#[test]
fn failed_typed_acquisition_leaves_trace_writer_at_property_before_recovery()
-> Result<(), Box<dyn Error>> {
    use rfp_core::script::json_trace::{State as TraceState, TraceError};
    let mut stream = reader("{actions:[{at:\"x\",pos:2}]}").with_trace_state();
    for _ in 0..5 {
        assert!(stream.read()?);
    }
    assert!(matches!(
        stream.read_as_double().err().as_ref().map(ReadError::kind),
        Some(ReadError::Number)
    ));
    assert_eq!(
        stream.trace_state().ok_or("missing trace state")?.state(),
        TraceState::Property
    );
    match stream.read() {
        Err(ReadError::Trace(TraceError::Invalid { path, token, .. })) => {
            assert_eq!(token, Token::PropertyName);
            assert_eq!(path, ClrString::from("actions[0]"));
        }
        result => return Err(format!("expected trace recovery failure, got {result:?}").into()),
    }
    Ok(())
}
