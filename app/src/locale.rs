//! Locale matching and the strings that live outside Slint (notifications, widget).
//!
//! UI strings are gettext catalogs in `app/translations/<name>/` (Slint `@tr`). Catalog
//! names are a language code ("de", "pt" for European Portuguese), or language + region
//! for variants ("pt_BR"). [`candidates`] lists the names to try for a system locale.

use std::sync::OnceLock;

use crate::background::Words;

/// The system locale the app started with ("de-AT", "pt_BR.UTF-8").
static LOCALE: OnceLock<String> = OnceLock::new();

pub(crate) fn set_current(locale: &str) {
    let _ = LOCALE.set(locale.to_string());
}

pub(crate) fn current() -> &'static str {
    LOCALE.get().map(String::as_str).unwrap_or("")
}

/// Catalog names to try for a locale like "pt-BR", "pt_BR.UTF-8" or "de", most specific
/// first: "pt_BR", then "pt". Norwegian "no"/"nn" falls back to Bokmål ("nb").
pub fn candidates(locale: &str) -> Vec<String> {
    let base = locale.split(['.', '@']).next().unwrap_or("");
    let parts: Vec<&str> = base.split(['_', '-']).filter(|p| !p.is_empty()).collect();
    let Some(lang) = parts.first().map(|l| l.to_lowercase()) else {
        return Vec::new();
    };
    // A region is two letters or three digits ("BR", "419"); a script four letters.
    let region = parts[1..]
        .iter()
        .find(|p| (p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic())) || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit())))
        .map(|r| r.to_uppercase());
    // Chinese catalogs are per script: zh_Hans (simplified), zh_Hant (traditional).
    // The script is explicit ("zh-Hant-TW") or follows from the region.
    if lang == "zh" {
        let script = parts[1..].iter().find(|p| p.len() == 4).map(|s| s.to_lowercase());
        let traditional = match script.as_deref() {
            Some("hant") => true,
            Some(_) => false,
            None => matches!(region.as_deref(), Some("TW" | "HK" | "MO")),
        };
        return vec![if traditional { "zh_Hant" } else { "zh_Hans" }.into(), "zh".into()];
    }
    let mut out = Vec::new();
    if let Some(r) = &region {
        out.push(format!("{lang}_{r}"));
    }
    out.push(lang.clone());
    if lang == "no" || lang == "nn" {
        out.push("nb".into());
    }
    out
}

/// Notification and widget strings for `locale` (English if there are none).
pub(crate) fn words(locale: &str) -> &'static Words {
    for name in candidates(locale) {
        if let Some((_, w)) = WORDS.iter().find(|(n, _)| *n == name) {
            return w;
        }
    }
    &WORDS[0].1
}

/// One entry per catalog name; English first (the fallback).
static WORDS: &[(&str, Words)] = &[
    (
        "en",
        Words {
            date: "%wd, %mon %d",
            today: "Today",
            tomorrow: "Tomorrow",
            cancelled: "Cancelled",
            substitution: "Substitution",
            room_change: "Room change",
            extra: "Extra lesson",
            exam: "Exam",
            weekdays: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
            months: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
        },
    ),
    (
        "de",
        Words {
            date: "%wd, %d. %mon",
            today: "Heute",
            tomorrow: "Morgen",
            cancelled: "Entfall",
            substitution: "Vertretung",
            room_change: "Raumänderung",
            extra: "Zusatzstunde",
            exam: "Prüfung",
            weekdays: ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"],
            months: ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"],
        },
    ),
    (
        "cs",
        Words {
            date: "%wd %d. %mon",
            today: "Dnes",
            tomorrow: "Zítra",
            cancelled: "Odpadá",
            substitution: "Suplování",
            room_change: "Změna učebny",
            extra: "Hodina navíc",
            exam: "Písemka",
            weekdays: ["Po", "Út", "St", "Čt", "Pá", "So", "Ne"],
            months: ["led", "úno", "bře", "dub", "kvě", "čvn", "čvc", "srp", "zář", "říj", "lis", "pro"],
        },
    ),
    (
        "da",
        Words {
            date: "%wd %d. %mon",
            today: "I dag",
            tomorrow: "I morgen",
            cancelled: "Aflyst",
            substitution: "Vikar",
            room_change: "Lokaleændring",
            extra: "Ekstratime",
            exam: "Prøve",
            weekdays: ["man.", "tir.", "ons.", "tor.", "fre.", "lør.", "søn."],
            months: ["jan.", "feb.", "mar.", "apr.", "maj", "jun.", "jul.", "aug.", "sep.", "okt.", "nov.", "dec."],
        },
    ),
    (
        "es",
        Words {
            date: "%wd, %d de %mon",
            today: "Hoy",
            tomorrow: "Mañana",
            cancelled: "Cancelada",
            substitution: "Sustitución",
            room_change: "Cambio de aula",
            extra: "Clase extra",
            exam: "Examen",
            weekdays: ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb", "Dom"],
            months: ["Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic"],
        },
    ),
    (
        "fi",
        Words {
            date: "%wd %d. %mon",
            today: "Tänään",
            tomorrow: "Huomenna",
            cancelled: "Peruttu",
            substitution: "Sijainen",
            room_change: "Tilamuutos",
            extra: "Lisätunti",
            exam: "Koe",
            weekdays: ["ma", "ti", "ke", "to", "pe", "la", "su"],
            months: ["tammi", "helmi", "maalis", "huhti", "touko", "kesä", "heinä", "elo", "syys", "loka", "marras", "joulu"],
        },
    ),
    (
        "fr",
        Words {
            date: "%wd %d %mon",
            today: "Aujourd'hui",
            tomorrow: "Demain",
            cancelled: "Annulé",
            substitution: "Remplacement",
            room_change: "Changement de salle",
            extra: "Cours supplémentaire",
            exam: "Examen",
            weekdays: ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."],
            months: ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."],
        },
    ),
    (
        "hr",
        Words {
            date: "%wd, %d. %mon",
            today: "Danas",
            tomorrow: "Sutra",
            cancelled: "Otkazano",
            substitution: "Zamjena",
            room_change: "Promjena učionice",
            extra: "Dodatni sat",
            exam: "Ispit",
            weekdays: ["Pon", "Uto", "Sri", "Čet", "Pet", "Sub", "Ned"],
            months: ["sij", "velj", "ožu", "tra", "svi", "lip", "srp", "kol", "ruj", "lis", "stu", "pro"],
        },
    ),
    (
        "hu",
        Words {
            date: "%mon %d., %wd",
            today: "Ma",
            tomorrow: "Holnap",
            cancelled: "Elmarad",
            substitution: "Helyettesítés",
            room_change: "Teremcsere",
            extra: "Plusz óra",
            exam: "Dolgozat",
            weekdays: ["H", "K", "Sze", "Cs", "P", "Szo", "V"],
            months: ["jan.", "febr.", "márc.", "ápr.", "máj.", "jún.", "júl.", "aug.", "szept.", "okt.", "nov.", "dec."],
        },
    ),
    (
        "it",
        Words {
            date: "%wd %d %mon",
            today: "Oggi",
            tomorrow: "Domani",
            cancelled: "Annullata",
            substitution: "Supplenza",
            room_change: "Cambio aula",
            extra: "Ora aggiuntiva",
            exam: "Verifica",
            weekdays: ["Lun", "Mar", "Mer", "Gio", "Ven", "Sab", "Dom"],
            months: ["Gen", "Feb", "Mar", "Apr", "Mag", "Giu", "Lug", "Ago", "Set", "Ott", "Nov", "Dic"],
        },
    ),
    (
        "ja",
        Words {
            date: "%mon%d日(%wd)",
            today: "今日",
            tomorrow: "明日",
            cancelled: "休講",
            substitution: "代講",
            room_change: "教室変更",
            extra: "補講",
            exam: "テスト",
            weekdays: ["月", "火", "水", "木", "金", "土", "日"],
            months: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
        },
    ),
    (
        "ko",
        Words {
            date: "%mon %d일 (%wd)",
            today: "오늘",
            tomorrow: "내일",
            cancelled: "휴강",
            substitution: "보강",
            room_change: "교실 변경",
            extra: "추가 수업",
            exam: "시험",
            weekdays: ["월", "화", "수", "목", "금", "토", "일"],
            months: ["1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월", "12월"],
        },
    ),
    (
        "nb",
        Words {
            date: "%wd %d. %mon",
            today: "I dag",
            tomorrow: "I morgen",
            cancelled: "Avlyst",
            substitution: "Vikar",
            room_change: "Romendring",
            extra: "Ekstratime",
            exam: "Prøve",
            weekdays: ["man.", "tir.", "ons.", "tor.", "fre.", "lør.", "søn."],
            months: ["jan.", "feb.", "mar.", "apr.", "mai", "jun.", "jul.", "aug.", "sep.", "okt.", "nov.", "des."],
        },
    ),
    (
        "nl",
        Words {
            date: "%wd %d %mon",
            today: "Vandaag",
            tomorrow: "Morgen",
            cancelled: "Uitval",
            substitution: "Vervanging",
            room_change: "Lokaalwijziging",
            extra: "Extra les",
            exam: "Toets",
            weekdays: ["ma", "di", "wo", "do", "vr", "za", "zo"],
            months: ["jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec"],
        },
    ),
    (
        "pl",
        Words {
            date: "%wd, %d %mon",
            today: "Dziś",
            tomorrow: "Jutro",
            cancelled: "Odwołane",
            substitution: "Zastępstwo",
            room_change: "Zmiana sali",
            extra: "Dodatkowa lekcja",
            exam: "Sprawdzian",
            weekdays: ["Pn", "Wt", "Śr", "Cz", "Pt", "So", "Nd"],
            months: ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"],
        },
    ),
    (
        "pt",
        Words {
            date: "%wd, %d de %mon",
            today: "Hoje",
            tomorrow: "Amanhã",
            cancelled: "Cancelada",
            substitution: "Substituição",
            room_change: "Mudança de sala",
            extra: "Aula extra",
            exam: "Teste",
            weekdays: ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"],
            months: ["Jan", "Fev", "Mar", "Abr", "Mai", "Jun", "Jul", "Ago", "Set", "Out", "Nov", "Dez"],
        },
    ),
    (
        "pt_BR",
        Words {
            date: "%wd, %d de %mon",
            today: "Hoje",
            tomorrow: "Amanhã",
            cancelled: "Cancelada",
            substitution: "Substituição",
            room_change: "Troca de sala",
            extra: "Aula extra",
            exam: "Prova",
            weekdays: ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"],
            months: ["Jan", "Fev", "Mar", "Abr", "Mai", "Jun", "Jul", "Ago", "Set", "Out", "Nov", "Dez"],
        },
    ),
    (
        "ro",
        Words {
            date: "%wd, %d %mon",
            today: "Azi",
            tomorrow: "Mâine",
            cancelled: "Anulată",
            substitution: "Suplinire",
            room_change: "Schimbare de sală",
            extra: "Oră suplimentară",
            exam: "Test",
            weekdays: ["lun", "mar", "mie", "joi", "vin", "sâm", "dum"],
            months: ["ian.", "feb.", "mar.", "apr.", "mai", "iun.", "iul.", "aug.", "sept.", "oct.", "nov.", "dec."],
        },
    ),
    (
        "ru",
        Words {
            date: "%wd, %d %mon",
            today: "Сегодня",
            tomorrow: "Завтра",
            cancelled: "Отмена",
            substitution: "Замена",
            room_change: "Смена кабинета",
            extra: "Дополнительный урок",
            exam: "Контрольная",
            weekdays: ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"],
            months: ["янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек."],
        },
    ),
    (
        "sk",
        Words {
            date: "%wd %d. %mon",
            today: "Dnes",
            tomorrow: "Zajtra",
            cancelled: "Odpadá",
            substitution: "Suplovanie",
            room_change: "Zmena učebne",
            extra: "Hodina navyše",
            exam: "Písomka",
            weekdays: ["Po", "Ut", "St", "Št", "Pi", "So", "Ne"],
            months: ["jan", "feb", "mar", "apr", "máj", "jún", "júl", "aug", "sep", "okt", "nov", "dec"],
        },
    ),
    (
        "sl",
        Words {
            date: "%wd, %d. %mon",
            today: "Danes",
            tomorrow: "Jutri",
            cancelled: "Odpade",
            substitution: "Nadomeščanje",
            room_change: "Menjava učilnice",
            extra: "Dodatna ura",
            exam: "Preizkus",
            weekdays: ["Pon", "Tor", "Sre", "Čet", "Pet", "Sob", "Ned"],
            months: ["jan.", "feb.", "mar.", "apr.", "maj", "jun.", "jul.", "avg.", "sep.", "okt.", "nov.", "dec."],
        },
    ),
    (
        "sv",
        Words {
            date: "%wd %d %mon",
            today: "Idag",
            tomorrow: "Imorgon",
            cancelled: "Inställd",
            substitution: "Vikarie",
            room_change: "Salsbyte",
            extra: "Extralektion",
            exam: "Prov",
            weekdays: ["mån", "tis", "ons", "tor", "fre", "lör", "sön"],
            months: ["jan", "feb", "mars", "apr", "maj", "juni", "juli", "aug", "sep", "okt", "nov", "dec"],
        },
    ),
    (
        "tr",
        Words {
            date: "%d %mon %wd",
            today: "Bugün",
            tomorrow: "Yarın",
            cancelled: "İptal",
            substitution: "Vekil öğretmen",
            room_change: "Derslik değişikliği",
            extra: "Ek ders",
            exam: "Sınav",
            weekdays: ["Pzt", "Sal", "Çar", "Per", "Cum", "Cmt", "Paz"],
            months: ["Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"],
        },
    ),
    (
        "uk",
        Words {
            date: "%wd, %d %mon",
            today: "Сьогодні",
            tomorrow: "Завтра",
            cancelled: "Скасовано",
            substitution: "Заміна",
            room_change: "Інший кабінет",
            extra: "Додатковий урок",
            exam: "Контрольна",
            weekdays: ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Нд"],
            months: ["січ.", "лют.", "бер.", "квіт.", "трав.", "черв.", "лип.", "серп.", "вер.", "жовт.", "лист.", "груд."],
        },
    ),
    (
        "zh_Hans",
        Words {
            date: "%mon%d日 %wd",
            today: "今天",
            tomorrow: "明天",
            cancelled: "停课",
            substitution: "代课",
            room_change: "换教室",
            extra: "加课",
            exam: "考试",
            weekdays: ["周一", "周二", "周三", "周四", "周五", "周六", "周日"],
            months: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
        },
    ),
    (
        "zh_Hant",
        Words {
            date: "%mon%d日 %wd",
            today: "今天",
            tomorrow: "明天",
            cancelled: "停課",
            substitution: "代課",
            room_change: "教室變更",
            extra: "加課",
            exam: "考試",
            weekdays: ["週一", "週二", "週三", "週四", "週五", "週六", "週日"],
            months: ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"],
        },
    ),
    // @@WORDS@@ (translations are added above this line)
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_candidates() {
        assert_eq!(candidates("pt-BR"), ["pt_BR", "pt"]);
        assert_eq!(candidates("pt_PT.UTF-8"), ["pt_PT", "pt"]);
        assert_eq!(candidates("de"), ["de"]);
        assert_eq!(candidates("sr-Latn-RS"), ["sr_RS", "sr"]);
        assert_eq!(candidates("es-419"), ["es_419", "es"]);
        assert_eq!(candidates("no_NO"), ["no_NO", "no", "nb"]);
        assert!(candidates("").is_empty());
        assert_eq!(candidates("zh-Hans-CN"), ["zh_Hans", "zh"]);
        assert_eq!(candidates("zh_TW"), ["zh_Hant", "zh"]);
        assert_eq!(candidates("zh-HK"), ["zh_Hant", "zh"]);
        assert_eq!(candidates("zh-Hant"), ["zh_Hant", "zh"]);
        assert_eq!(candidates("zh"), ["zh_Hans", "zh"]);
    }

    #[test]
    fn every_language_is_complete() {
        for (name, w) in WORDS {
            for p in ["%wd", "%d", "%mon"] {
                assert!(w.date.contains(p), "{name}: date pattern lacks {p}");
            }
            assert!(w.weekdays.iter().chain(&w.months).all(|s| !s.is_empty()), "{name}");
            for field in [w.today, w.tomorrow, w.cancelled, w.substitution, w.room_change, w.extra, w.exam] {
                assert!(!field.is_empty(), "{name}");
            }
        }
        assert!(WORDS.len() >= 26, "en, de and the translations");
    }

    #[test]
    fn words_fall_back_to_english() {
        assert_eq!(words("de-AT").today, "Heute");
        assert_eq!(words("xx").today, "Today");
        assert_eq!(words("").today, "Today");
    }
}
