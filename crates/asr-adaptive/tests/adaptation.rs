use asr_adaptive::{Vocabulary, evaluate};

#[test]
fn selected_terms_prioritize_explicit_corrections() {
    let mut v = Vocabulary::new();
    v.add("Kubernetes").unwrap();
    v.add("Celery").unwrap();
    v.record_feedback("Kubernetes", true).unwrap();
    assert_eq!(v.plan(1, 1.3).unwrap().phrases(), ["Kubernetes"]);
}

#[test]
fn false_activations_suppress_a_term_without_rewriting_text() {
    let mut v = Vocabulary::new();
    v.add("Celery").unwrap();
    v.record_feedback("Celery", false).unwrap();
    assert!(v.plan(32, 1.3).unwrap().phrases().is_empty());
    v.record_feedback("Celery", true).unwrap();
    v.record_feedback("Celery", true).unwrap();
    assert_eq!(v.plan(32, 1.3).unwrap().phrases(), ["Celery"]);
}

#[test]
fn duplicate_case_variants_use_one_context_slot() {
    let mut v = Vocabulary::new();
    v.add("PostgreSQL").unwrap();
    v.add("postgresql").unwrap();
    assert_eq!(v.plan(32, 1.3).unwrap().phrases(), ["PostgreSQL"]);
}

#[test]
fn malformed_inputs_and_excessive_bias_are_rejected() {
    let mut v = Vocabulary::new();
    assert!(v.add(" ").is_err());
    assert!(v.add("a\nb").is_err());
    assert!(v.add(&"a".repeat(257)).is_err());
    assert!(v.plan(33, 1.3).is_err());
    assert!(v.plan(1, f32::NAN).is_err());
    assert!(v.plan(1, 4.0).is_err());
    assert!(v.plan(1, 0.0).is_err());
}

#[test]
fn measures_keyword_misses_and_false_insertions_separately() {
    let m = evaluate(
        "Restart the Celery worker.",
        "Restart the salary worker.",
        &["Celery"],
    );
    assert_eq!(
        (
            m.reference_words,
            m.word_errors,
            m.expected_terms,
            m.matched_terms,
            m.extra_terms
        ),
        (4, 1, 1, 0, 0)
    );
    let m = evaluate("Check the salary.", "Check the Celery.", &["Celery"]);
    assert_eq!(
        (m.expected_terms, m.matched_terms, m.extra_terms),
        (0, 0, 1)
    );
}

#[test]
fn handles_repeated_phrases_case_punctuation_and_identifiers() {
    let m = evaluate(
        "Check Cargo.lock, get_patient and get_patient.",
        "check cargo.lock get_patient and get patient",
        &["Cargo.lock", "get_patient", "GET_PATIENT"],
    );
    assert_eq!(
        (
            m.reference_words,
            m.word_errors,
            m.expected_terms,
            m.matched_terms,
            m.extra_terms
        ),
        (5, 2, 3, 2, 0)
    );
}

#[test]
fn counts_insertions_and_deletions() {
    assert_eq!(evaluate("one two", "one three two", &[]).word_errors, 1);
    assert_eq!(evaluate("one two", "", &[]).word_errors, 2);
    assert_eq!(evaluate("", "one two", &[]).word_errors, 2);
}

#[test]
fn distinguishes_technical_symbols_at_word_boundaries() {
    let m = evaluate("Use C++ and C#.", "Use C and C.", &["C++", "C#"]);
    assert_eq!(
        (m.word_errors, m.expected_terms, m.matched_terms),
        (2, 2, 0)
    );
}

#[test]
fn undefined_rates_and_corpus_aggregation_are_explicit() {
    let mut m = evaluate("", "unexpected", &[]);
    assert_eq!(m.word_error_rate(), None);
    assert_eq!(m.term_recall(), None);
    m.accumulate(&evaluate("One two.", "One two.", &["two"]));
    assert_eq!(m.word_error_rate(), Some(0.5));
    assert_eq!(m.term_recall(), Some(1.0));
}
