use std::borrow::Cow;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};

use fluent::FluentValue;
use mooni18n::{
    I18nEngine, I18nError, MissingKeyPolicy, normalize_language_code, normalize_locale,
    parse_locale, tr_with, with_thread_locale,
};
use pretty_assertions::assert_eq;

#[derive(Debug)]
struct CustomDisplay(u16);

impl fmt::Display for CustomDisplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "code#{:03}", self.0)
    }
}

#[test]
fn test_typed_numeric_arguments_and_cldr_plurals() {
    let engine = I18nEngine::builder()
        .with_resource(
            "en-US",
            "apples = {$count ->
                [one] {$count} apple
               *[other] {$count} apples
            }",
        )
        .with_resource(
            "ru-RU",
            "apples = {$count ->
                [one] {$count} yabloko
                [few] {$count} yabloka
                [many] {$count} yablok
               *[other] {$count} yabloka
            }",
        )
        .build();

    // Unsuffixed integer literals must resolve as FluentValue::Number for CLDR plurals
    engine.set_locale("en");
    assert_eq!(tr_with!(engine, "apples", "count" => 1), "1 apple");
    assert_eq!(tr_with!(engine, "apples", "count" => 2), "2 apples");
    assert_eq!(tr_with!(engine, "apples", "count" => 5), "5 apples");

    engine.set_locale("ru");
    assert_eq!(tr_with!(engine, "apples", "count" => 1), "1 yabloko");
    assert_eq!(tr_with!(engine, "apples", "count" => 2), "2 yabloka");
    assert_eq!(tr_with!(engine, "apples", "count" => 5), "5 yablok");
    assert_eq!(tr_with!(engine, "apples", "count" => 21), "21 yabloko");
}

#[test]
fn test_mixed_argument_types_and_display_fallback() {
    let engine = I18nEngine::builder()
        .with_default_locale("en")
        .with_resource(
            "en",
            "summary = path={$path} ok={$ok} ratio={$ratio} tag={$tag} custom={$custom} slice={$slice} ref={$r}",
        )
        .build();

    let path = PathBuf::from("data/cache.bin");
    let tag: Cow<'_, str> = Cow::Borrowed("alpha");
    let custom = CustomDisplay(7);
    let r: u32 = 99;
    let slice = "hello";

    let rendered = tr_with!(
        engine,
        "summary",
        "path" => path.display(),
        "ok" => true,
        "ratio" => 1.5_f64,
        "tag" => tag,
        "custom" => custom,
        "slice" => slice,
        "r" => &r,
    );

    assert_eq!(
        rendered,
        "path=data/cache.bin ok=true ratio=1.5 tag=alpha custom=code#007 slice=hello ref=99"
    );
}

#[test]
fn test_message_attributes_and_dot_syntax() {
    let engine = I18nEngine::builder()
        .with_resource(
            "en-US",
            "login-input = Sign In\n    .placeholder = Enter {$field}\n    .aria-label = Login field",
        )
        .with_resource(
            "ru-RU",
            "login-input = Voyti\n    .placeholder = Vvedite {$field}",
        )
        .build();

    engine.set_locale("ru");
    let mut args = mooni18n::FluentArgs::new();
    args.set("field", "login");

    assert_eq!(engine.translate("login-input", None), "Voyti");
    assert_eq!(
        engine.translate_attr("login-input", "placeholder", Some(&args)),
        "Vvedite login"
    );
    assert_eq!(
        engine.translate("login-input.placeholder", Some(&args)),
        "Vvedite login"
    );
    // Attribute missing in ru-RU falls back to en-US automatically
    assert_eq!(
        engine.translate_attr("login-input", "aria-label", None),
        "Login field"
    );
    assert_eq!(engine.translate("login-input.aria-label", None), "Login field");
}

#[test]
fn test_bcp47_normalization_and_regional_fallback_chains() {
    assert_eq!(normalize_locale("ru_ru.UTF-8"), Some("ru-RU".to_string()));
    assert_eq!(normalize_locale("zh_hans_cn"), Some("zh-Hans-CN".to_string()));
    assert_eq!(normalize_locale("sr_rs@latin"), Some("sr-RS".to_string()));
    assert_eq!(normalize_language_code(Some("pt_BR")), "pt");
    assert_eq!(normalize_language_code(Some("ja-JP")), "ja");
    assert_eq!(normalize_language_code(None), "en");

    let engine = I18nEngine::builder()
        .with_fallback_locales(["en"])
        .with_resource("en", "only-en = EN fallback\ngreeting = Hello\ncity = London")
        .with_resource("pt", "greeting = Olá\ncity = Lisboa")
        .with_resource("pt-BR", "city = São Paulo")
        .with_resource("ru-RU", "greeting = Privet")
        .build();

    // pt-BR overrides city, inherits greeting from pt, and falls back to en for only-en
    engine.set_locale("pt-BR");
    assert_eq!(engine.translate("city", None), "São Paulo");
    assert_eq!(engine.translate("greeting", None), "Olá");
    assert_eq!(engine.translate("only-en", None), "EN fallback");

    // Requesting base "ru" resolves registered "ru-RU"
    engine.set_locale("ru");
    assert_eq!(engine.translate("greeting", None), "Privet");
    assert_eq!(engine.translate("only-en", None), "EN fallback");
}

#[test]
fn test_thread_locale_nesting_and_panic_safety() {
    let engine = I18nEngine::builder()
        .with_default_locale("en")
        .with_resource("en", "lang = EN")
        .with_resource("ru", "lang = RU")
        .with_resource("de", "lang = DE")
        .build();

    assert_eq!(engine.translate("lang", None), "EN");

    let outer = with_thread_locale("ru", || {
        let a = engine.translate("lang", None);
        let b = with_thread_locale("de", || engine.translate("lang", None));
        let c = engine.translate("lang", None);
        (a, b, c)
    });
    assert_eq!(
        outer,
        ("RU".to_string(), "DE".to_string(), "RU".to_string())
    );
    assert_eq!(engine.translate("lang", None), "EN");

    // Ensure panic inside scope unwinds cleanly and restores the previous locale
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_thread_locale("de", || {
            assert_eq!(engine.translate("lang", None), "DE");
            panic!("intentional test panic");
        });
    }));
    assert!(res.is_err());
    assert_eq!(engine.translate("lang", None), "EN");
}

#[cfg(feature = "tokio")]
#[tokio::test]
async fn test_async_task_locale_isolation() {
    use mooni18n::{TASK_LOCALE, with_task_locale};

    let engine = Arc::new(
        I18nEngine::builder()
            .with_default_locale("en")
            .with_resource("en", "ping = English")
            .with_resource("ru", "ping = Russian")
            .with_resource("ja", "ping = Japanese")
            .build(),
    );

    let e1 = Arc::clone(&engine);
    let e2 = Arc::clone(&engine);
    let e3 = Arc::clone(&engine);

    let (r1, r2, r3) = tokio::join!(
        with_task_locale("ru", async move {
            tokio::task::yield_now().await;
            e1.translate("ping", None)
        }),
        TASK_LOCALE.scope("ja".to_string(), async move {
            tokio::task::yield_now().await;
            e2.translate("ping", None)
        }),
        async move { e3.translate("ping", None) },
    );

    assert_eq!(r1, "Russian");
    assert_eq!(r2, "Japanese");
    assert_eq!(r3, "English");
}

#[test]
fn test_missing_key_policies_isolating_and_newlines() {
    let engine = I18nEngine::builder()
        .with_default_locale("en")
        .with_resource("en", "pair = {$a}-{$b}\nmultiline = line1\\nline2")
        .build();

    // BiDi isolation disabled by default -> no \u{2068}/\u{2069}
    let mut args = mooni18n::FluentArgs::new();
    args.set("a", "X");
    args.set("b", "Y");
    assert_eq!(engine.translate("pair", Some(&args)), "X-Y");
    assert_eq!(engine.translate("multiline", None), "line1\nline2");

    // Toggle BiDi isolation & unescape newlines at runtime
    engine.set_use_isolating(true);
    engine.set_unescape_newlines(false);
    assert_eq!(
        engine.translate("pair", Some(&args)),
        "\u{2068}X\u{2069}-\u{2068}Y\u{2069}"
    );
    assert_eq!(engine.translate("multiline", None), "line1\\nline2");

    // Missing key policies
    assert_eq!(engine.translate("absent", None), "[absent]");
    engine.set_missing_key_policy(MissingKeyPolicy::RawKey);
    assert_eq!(engine.translate("absent", None), "absent");
    engine.set_missing_key_policy(MissingKeyPolicy::Empty);
    assert_eq!(engine.translate("absent", None), "");
    engine.set_missing_key_policy(MissingKeyPolicy::Custom(Arc::new(|k| {
        format!("MISSING::{k}")
    })));
    assert_eq!(engine.translate("absent", None), "MISSING::absent");
    assert_eq!(engine.try_translate("absent", None), None);
}

#[test]
fn test_custom_fluent_function_registration() {
    let engine = I18nEngine::new();
    engine.register_resource("en", "loud = { UPPER($word) }!");
    engine.register_function("UPPER", |args, _| match args.first() {
        Some(FluentValue::String(s)) => FluentValue::String(s.to_uppercase().into()),
        other => other.cloned().unwrap_or(FluentValue::None),
    });

    // Also applies to bundles registered AFTER register_function
    engine.register_resource("ru", "loud = { UPPER($word) }!!!");

    let mut args = mooni18n::FluentArgs::new();
    args.set("word", "mooni18n");

    assert_eq!(engine.translate_in("en", "loud", Some(&args)), "MOONI18N!");
    assert_eq!(engine.translate_in("ru", "loud", Some(&args)), "MOONI18N!!!");
}

#[test]
fn test_directory_loading_and_parity_auditing() {
    let temp_root = std::env::temp_dir().join(format!("mooni18n_dir_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_root);
    let en_dir = temp_root.join("en-US");
    let ru_dir = temp_root.join("ru-RU");
    std::fs::create_dir_all(&en_dir).unwrap();
    std::fs::create_dir_all(&ru_dir).unwrap();

    std::fs::write(
        en_dir.join("common.ftl"),
        "app-title = Moon\nbtn-ok = OK\n    .tooltip = Confirm",
    )
    .unwrap();
    std::fs::write(en_dir.join("errors.ftl"), "err-timeout = Timed out").unwrap();
    std::fs::write(ru_dir.join("common.ftl"), "app-title = Luna\nbtn-ok = OK").unwrap();
    // Non-.ftl file should be ignored
    std::fs::write(ru_dir.join("README.txt"), "ignored").unwrap();

    let engine = I18nEngine::new();
    let count = engine.load_dir(&temp_root).unwrap();
    assert_eq!(count, 3);
    assert_eq!(
        engine.available_locales(),
        vec!["en-US".to_string(), "ru-RU".to_string()]
    );
    assert!(engine.has_key_in("en", "btn-ok.tooltip"));
    assert!(!engine.has_key_in("ru", "btn-ok.tooltip"));

    assert_eq!(
        engine.missing_keys("en-US", "ru-RU"),
        vec!["btn-ok.tooltip".to_string(), "err-timeout".to_string()]
    );

    let _ = std::fs::remove_dir_all(&temp_root);
}

#[test]
fn test_strict_validation_errors_and_thread_safety() {
    let engine = Arc::new(I18nEngine::new());

    assert!(matches!(
        parse_locale("not_a_valid_locale_123456"),
        Err(I18nError::InvalidLocale { .. })
    ));
    assert!(matches!(
        engine.try_register_resource("en", "broken = { $unclosed"),
        Err(I18nError::Parse { .. })
    ));
    assert!(matches!(
        engine.load_dir(PathBuf::from("non_existent_mooni18n_dir_xyz")),
        Err(I18nError::InvalidDirectory(_))
    ));

    engine.try_register_resource("en", "k = base").unwrap();

    let threads = 6;
    let barrier = Arc::new(Barrier::new(threads));
    let mut handles = Vec::with_capacity(threads);

    for idx in 0..threads {
        let eng = Arc::clone(&engine);
        let b = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            b.wait();
            if idx % 2 == 0 {
                eng.register_resource("en", format!("dyn-{idx} = val-{idx}"));
            } else {
                let _ = eng.translate("k", None);
                let _ = eng.available_locales();
            }
        }));
    }

    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(engine.translate_in("en", "k", None), "base");
}
