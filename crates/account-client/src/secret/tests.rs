use super::*;

fn at(s: &str) -> SecretRef {
    SecretRef(s.into())
}

fn value(s: &str) -> SecretValue {
    SecretValue::new(s.as_bytes().to_vec()).expect("valid value")
}

#[test]
fn a_value_is_bounded_and_never_shown() {
    assert!(SecretValue::new(Vec::new()).is_none());
    assert!(SecretValue::new(vec![1; MAX_SECRET_LEN + 1]).is_none());
    assert!(SecretValue::new(vec![1; MAX_SECRET_LEN]).is_some());
    let v = value("hunter2-token");
    assert!(!format!("{v:?}").contains("hunter2"));
    assert_eq!(v.expose(), b"hunter2-token");
}

#[test]
fn the_memory_store_puts_gets_and_deletes() {
    let s = MemoryStore::default();
    let r = at("accounts/oembed:example");
    assert_eq!(s.get(&r).map(|v| v.is_none()), Ok(true));
    s.put(&r, &value("one")).expect("put");
    assert_eq!(s.get(&r).ok().flatten().map(|v| v.expose().to_vec()), Some(b"one".to_vec()));
    s.put(&r, &value("two")).expect("overwrite");
    assert_eq!(s.get(&r).ok().flatten().map(|v| v.expose().to_vec()), Some(b"two".to_vec()));
    s.delete(&r).expect("delete");
    assert!(s.get(&r).expect("get").is_none());
    s.delete(&r).expect("deleting nothing is fine");
}

#[test]
fn an_invalid_reference_is_refused_by_every_call() {
    let s = MemoryStore::default();
    for bad in ["", "A", "a b", "../x", "a//b", "/a"] {
        let r = at(bad);
        assert_eq!(s.put(&r, &value("x")), Err(SecretError::Invalid), "{bad:?}");
        assert!(matches!(s.get(&r), Err(SecretError::Invalid)), "{bad:?}");
        assert_eq!(s.delete(&r), Err(SecretError::Invalid), "{bad:?}");
    }
}

#[test]
fn without_a_store_every_call_says_so_and_nothing_is_kept() {
    let s = NoStore;
    let r = at("accounts/oembed:example");
    assert_eq!(s.put(&r, &value("x")), Err(SecretError::NoSecretStore));
    assert!(matches!(s.get(&r), Err(SecretError::NoSecretStore)));
    assert_eq!(s.delete(&r), Err(SecretError::NoSecretStore));
    assert_eq!(SecretError::NoSecretStore.code(), ErrorCode::NoSecretStore);
}

#[test]
fn a_poisoned_lock_is_not_fatal() {
    let s = std::sync::Arc::new(MemoryStore::default());
    let s2 = s.clone();
    let _ = std::thread::spawn(move || {
        let _g = s2.items.lock().expect("lock");
        std::panic::resume_unwind(Box::new("poison"));
    })
    .join();
    let r = at("accounts/x");
    s.put(&r, &value("v")).expect("put after poison");
    assert!(s.get(&r).expect("get").is_some());
}
