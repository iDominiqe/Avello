//! Lightweight multi-language localization for Avello Native.
//! Supports Russian (source), English, German, Spanish, and French.
mod dict;

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Ru,
    En,
    De,
    Es,
    Fr,
}

pub const LANGS: [Lang; 5] = [Lang::Ru, Lang::En, Lang::De, Lang::Es, Lang::Fr];

impl Lang {
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::Ru => "Русский",
            Self::En => "English",
            Self::De => "Deutsch",
            Self::Es => "Español",
            Self::Fr => "Français",
        }
    }

    pub const fn bcp47(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::En => "en-US",
            Self::De => "de",
            Self::Es => "es",
            Self::Fr => "fr",
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Ru => 0,
            Self::En => 1,
            Self::De => 2,
            Self::Es => 3,
            Self::Fr => 4,
        }
    }
}

thread_local! {
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::Ru) };
}

pub fn get() -> Lang {
    CURRENT.with(Cell::get)
}

pub fn set(lang: Lang) {
    CURRENT.with(|v| v.set(lang));
}

pub fn pick<'a>(variants: [&'a str; 5]) -> &'a str {
    variants[get().index()]
}

fn table() -> &'static HashMap<&'static str, [&'static str; 4]> {
    static MAP: OnceLock<HashMap<&'static str, [&'static str; 4]>> = OnceLock::new();
    MAP.get_or_init(|| dict::ENTRIES.iter().copied().collect())
}

pub fn tr_static(s: &str) -> Option<&'static str> {
    let lang = get();
    if lang == Lang::Ru {
        return None;
    }
    table().get(s).map(|arr| arr[lang.index() - 1])
}

/// Translates any UI caption, popup menu row, shortcut line, or formatted runtime label.
pub fn tr<'a>(s: &'a str) -> Cow<'a, str> {
    let lang = get();
    if lang == Lang::Ru || s.is_empty() {
        return Cow::Borrowed(s);
    }
    if let Some(hit) = tr_static(s) {
        return Cow::Borrowed(hit);
    }
    if let Some((head, tail)) = s.split_once('\t') {
        if let Some(inner) = tr_dynamic(head) {
            return Cow::Owned(format!("{inner}\t{tail}"));
        }
    }
    if let Some(rest) = s.strip_prefix("✓  ") {
        let translated = tr_dynamic(rest).unwrap_or_else(|| Cow::Borrowed(rest));
        return Cow::Owned(format!("✓  {translated}"));
    }
    if let Some(rest) = s.strip_prefix("     ") {
        let translated = tr_dynamic(rest).unwrap_or_else(|| Cow::Borrowed(rest));
        return Cow::Owned(format!("     {translated}"));
    }
    tr_dynamic(s).unwrap_or(Cow::Borrowed(s))
}

pub fn wide_tr(s: &str) -> Vec<u16> {
    let t = tr(s);
    t.encode_utf16().chain(Some(0)).collect()
}

fn tr_dynamic<'a>(s: &'a str) -> Option<Cow<'a, str>> {
    if let Some(hit) = tr_static(s) {
        return Some(Cow::Borrowed(hit));
    }
    let idx = get().index();
    let p = |v: [&'static str; 5]| v[idx];

    if let Some(n) = s.strip_prefix("Активных: ") {
        return Some(Cow::Owned(format!(
            "{}: {n}",
            p(["Активных", "Active", "Aktiv", "Activas", "Actifs"])
        )));
    }
    if let Some(n) = s.strip_prefix("Файлов: ") {
        return Some(Cow::Owned(format!(
            "{}: {n}",
            p(["Файлов", "Files", "Dateien", "Archivos", "Fichiers"])
        )));
    }
    if let Some(n) = s.strip_prefix("Одновременно  ") {
        return Some(Cow::Owned(format!(
            "{}  {n}",
            p(["Одновременно", "Parallel", "Parallel", "En paralelo", "En parallèle"])
        )));
    }
    if let Some(n) = s.strip_prefix("Одновременно · ") {
        return Some(Cow::Owned(format!(
            "{} · {n}",
            p(["Одновременно", "Parallel", "Parallel", "En paralelo", "En parallèle"])
        )));
    }
    if let Some(n) = s.strip_prefix("Заблокировано · ") {
        return Some(Cow::Owned(format!(
            "{} · {n}",
            p(["Заблокировано", "Blocked", "Blockiert", "Bloqueado", "Bloqué"])
        )));
    }
    if let Some(fps) = s.strip_prefix("Частота кадров    ·    ") {
        let fps_tr = tr(fps);
        return Some(Cow::Owned(format!(
            "{}    ·    {fps_tr}",
            p(["Частота кадров", "Frame rate", "Bildrate", "Fotogramas", "Fréquence"])
        )));
    }
    if let Some(v) = s.strip_prefix("Авто (").and_then(|r| r.strip_suffix(" Гц)")) {
        return Some(Cow::Owned(format!(
            "Auto ({v} {})",
            p(["Гц", "Hz", "Hz", "Hz", "Hz"])
        )));
    }
    if let Some(v) = s.strip_suffix(" Гц") {
        return Some(Cow::Owned(format!(
            "{v} {}",
            p(["Гц", "Hz", "Hz", "Hz", "Hz"])
        )));
    }
    if let Some(v) = s.strip_suffix(" пкс") {
        return Some(Cow::Owned(format!("{v} px")));
    }
    if let Some(v) = s.strip_suffix(" ГБ") {
        return Some(Cow::Owned(format!(
            "{v} {}",
            p(["ГБ", "GB", "GB", "GB", "Go"])
        )));
    }
    if let Some(v) = s.strip_suffix(" МБ") {
        return Some(Cow::Owned(format!(
            "{v} {}",
            p(["МБ", "MB", "MB", "MB", "Mo"])
        )));
    }
    if let Some(v) = s.strip_suffix(" КБ") {
        return Some(Cow::Owned(format!(
            "{v} {}",
            p(["КБ", "KB", "KB", "KB", "Ko"])
        )));
    }
    if let Some(v) = s.strip_suffix(" Б") {
        if v.chars().all(|c| c.is_ascii_digit()) {
            return Some(Cow::Owned(format!(
                "{v} {}",
                p(["Б", "B", "B", "B", "o"])
            )));
        }
    }
    if let Some(v) = s.strip_suffix(" потоков") {
        return Some(Cow::Owned(format!(
            "{v} {}",
            p(["потоков", "threads", "Threads", "hilos", "fils"])
        )));
    }
    if s == "4 потока" {
        return Some(Cow::Owned(format!(
            "4 {}",
            p(["потока", "threads", "Threads", "hilos", "fils"])
        )));
    }
    if let Some(v) = s.strip_suffix(" мин") {
        return Some(Cow::Owned(format!(
            "{v} {}",
            p(["мин", "min", "Min.", "min", "min"])
        )));
    }
    if let Some(v) = s.strip_suffix("  ·  Правка") {
        return Some(Cow::Owned(format!(
            "{v}  ·  {}",
            p(["Правка", "Edit", "Bearbeiten", "Editar", "Éditer"])
        )));
    }
    if let Some(v) = s.strip_prefix("Сейчас · ") {
        let rest = tr(v);
        return Some(Cow::Owned(format!(
            "{} · {rest}",
            p(["Сейчас", "Now", "Aktuell", "Ahora", "Actuel"])
        )));
    }
    if let Some(inner) = s.strip_prefix("Все (").and_then(|r| r.strip_suffix(')')) {
        return Some(Cow::Owned(format!(
            "{} ({inner})",
            p(["Все", "All", "Alle", "Todos", "Tous"])
        )));
    }
    if let Some((a, b)) = s.split_once(" из ") {
        if a.chars().all(|c| c.is_ascii_digit()) && b.chars().all(|c| c.is_ascii_digit()) {
            return Some(Cow::Owned(format!(
                "{a} {} {b}",
                p(["из", "of", "von", "de", "sur"])
            )));
        }
    }
    if let Some(v) = s.strip_prefix("Профиль: ") {
        let rest = tr(v);
        return Some(Cow::Owned(format!(
            "{}: {rest}",
            p(["Профиль", "Profile", "Profil", "Perfil", "Profil"])
        )));
    }
    if let Some(v) = s.strip_prefix("Не удалось скачать медиа: ") {
        return Some(Cow::Owned(format!(
            "{}: {v}",
            p(["Не удалось скачать медиа", "Failed to download media", "Medien-Download fehlgeschlagen", "Error al descargar multimedia", "Échec du téléchargement média"])
        )));
    }
    if let Some(v) = s.strip_prefix("Перевод · ") {
        let rest = tr(v);
        return Some(Cow::Owned(format!(
            "{} · {rest}",
            p(["Перевод", "Translating", "Übersetzung", "Traduciendo", "Traduction"])
        )));
    }
    if let Some(inner) = s.strip_prefix("Перевести (").and_then(|r| r.strip_suffix(')')) {
        let rest = tr(inner);
        return Some(Cow::Owned(format!(
            "{} ({rest})",
            p(["Перевести", "Translate", "Übersetzen", "Traducir", "Traduire"])
        )));
    }
    if let Some(v) = s.strip_prefix("Переведено · ") {
        let rest = tr(v);
        return Some(Cow::Owned(format!(
            "{} · {rest}",
            p(["Переведено", "Translated", "Übersetzt", "Traducido", "Traduit"])
        )));
    }
    if let Some(v) = s.strip_prefix("Профиль создан: ") {
        return Some(Cow::Owned(format!(
            "{}: {v}",
            p(["Профиль создан", "Profile created", "Profil erstellt", "Perfil creado", "Profil créé"])
        )));
    }
    if let Some(v) = s.strip_prefix("Открыт профиль: ") {
        return Some(Cow::Owned(format!(
            "{}: {v}",
            p(["Открыт профиль", "Profile opened", "Profil geöffnet", "Perfil abierto", "Profil ouvert"])
        )));
    }
    if let Some(v) = s.strip_prefix("Цвет: ") {
        let col = tr(v);
        return Some(Cow::Owned(format!(
            "{}: {col}",
            p(["Цвет", "Color", "Farbe", "Color", "Couleur"])
        )));
    }
    if let Some(v) = s.strip_prefix("Значок: ") {
        let icon = tr(v);
        return Some(Cow::Owned(format!(
            "{}: {icon}",
            p(["Значок", "Icon", "Symbol", "Icono", "Icône"])
        )));
    }
    if let Some(v) = s.strip_prefix("Установлено: ") {
        return Some(Cow::Owned(format!(
            "{}: {v}",
            p(["Установлено", "Installed", "Installiert", "Instalado", "Installé"])
        )));
    }
    if let Some(v) = s.strip_prefix("Включено: ") {
        return Some(Cow::Owned(format!(
            "{}: {v}",
            p(["Включено", "Enabled", "Aktiviert", "Activado", "Activé"])
        )));
    }
    if let Some(v) = s.strip_prefix("Отключено: ") {
        return Some(Cow::Owned(format!(
            "{}: {v}",
            p(["Отключено", "Disabled", "Deaktiviert", "Desactivado", "Désactivé"])
        )));
    }
    if let Some(v) = s.strip_prefix("Примерка   /   ") {
        return Some(Cow::Owned(format!(
            "{}   /   {v}",
            p(["Примерка", "Preview", "Vorschau", "Vista previa", "Aperçu"])
        )));
    }
    if let Some(v) = s.strip_prefix("Скачать  ·  ") {
        let rest = tr(v);
        return Some(Cow::Owned(format!(
            "{}  ·  {rest}",
            p(["Скачать", "Download", "Herunterladen", "Descargar", "Télécharger"])
        )));
    }
    if let Some(v) = s.strip_prefix("Контраст OK (") {
        return Some(Cow::Owned(format!(
            "{} ({v}",
            p(["Контраст OK", "Contrast OK", "Kontrast OK", "Contraste OK", "Contraste OK"])
        )));
    }
    if let Some(v) = s.strip_prefix("Низкий контраст (") {
        return Some(Cow::Owned(format!(
            "{} ({v}",
            p(["Низкий контраст", "Low contrast", "Geringer Kontrast", "Bajo contraste", "Faible contraste"])
        )));
    }
    if let Some(v) = s.strip_prefix("Обои: ").and_then(|r| r.strip_suffix(" КиБ")) {
        return Some(Cow::Owned(format!(
            "{}: {v} {}",
            p(["Обои", "Wallpaper", "Hintergrund", "Fondo", "Fond"]),
            p(["КиБ", "KiB", "KiB", "KiB", "Kio"])
        )));
    }
    if let Some(v) = s.strip_prefix("Доступно обновление Avello v") {
        return Some(Cow::Owned(match get() {
            Lang::Ru => s.into(),
            Lang::En => format!("Avello v{v} update available"),
            Lang::De => format!("Update Avello v{v} verfügbar"),
            Lang::Es => format!("Actualización Avello v{v} disponible"),
            Lang::Fr => format!("Mise à jour Avello v{v} disponible"),
        }));
    }
    if let Some(v) = s.strip_prefix("Вернуться к версии ") {
        return Some(Cow::Owned(format!(
            "{} {v}",
            p(["Вернуться к версии", "Revert to version", "Zurück zu Version", "Volver a la versión", "Revenir à la version"])
        )));
    }
    if let Some(v) = s.strip_prefix("Пакет: ") {
        if let Some((pkg, layout)) = v.split_once("  ·  ") {
            let l_tr = tr(layout);
            return Some(Cow::Owned(format!(
                "{}: {pkg}  ·  {l_tr}",
                p(["Пакет", "Package", "Paket", "Paquete", "Paquet"])
            )));
        }
    }
    if let Some(rest) = s.strip_prefix("Скругление ") {
        let translated = rest
            .replace("Часы", p(["Часы", "Clock", "Uhr", "Reloj", "Horloge"]))
            .replace("Поиск", p(["Поиск", "Search", "Suche", "Búsqueda", "Recherche"]))
            .replace("Без обоев", tr("Без обоев").as_ref())
            .replace("Обои:", &format!("{}:", p(["Обои", "Wallpaper", "Hintergrund", "Fondo", "Fond"])))
            .replace("КиБ", p(["КиБ", "KiB", "KiB", "KiB", "Kio"]));
        return Some(Cow::Owned(format!(
            "{} {translated}",
            p(["Скругление", "Radius", "Radius", "Radio", "Rayon"])
        )));
    }
    if s.starts_with("Контраст текста ") {
        let translated = s
            .replace("Контраст текста", p(["Контраст текста", "Text contrast", "Textkontrast", "Contraste texto", "Contraste texte"]))
            .replace("мин.", p(["мин.", "min.", "min.", "mín.", "min."]))
            .replace("Акцента", p(["Акцента", "Accent", "Akzent", "Acento", "Accent"]));
        return Some(Cow::Owned(translated));
    }
    if let Some(v) = s.strip_prefix("Заблокировано · ") {
        return Some(Cow::Owned(format!(
            "{} · {v}",
            p(["Заблокировано", "Blocked", "Blockiert", "Bloqueado", "Bloqué"])
        )));
    }
    if let Some(v) = s.strip_prefix("Скачать Avello v") {
        return Some(Cow::Owned(format!(
            "{} Avello v{v}",
            p(["Скачать", "Download", "Herunterladen", "Descargar", "Télécharger"])
        )));
    }
    if let Some(v) = s
        .strip_prefix("Обновление Avello v")
        .and_then(|r| r.strip_suffix(" проверено и готово к установке"))
    {
        return Some(Cow::Owned(match get() {
            Lang::Ru => s.into(),
            Lang::En => format!("Avello v{v} update verified and ready to install"),
            Lang::De => format!("Update Avello v{v} geprüft und bereit zur Installation"),
            Lang::Es => format!("Actualización Avello v{v} verificada y lista para instalar"),
            Lang::Fr => format!("Mise à jour Avello v{v} vérifiée et prête à installer"),
        }));
    }
    if let Some(base) = s.strip_suffix(" · выкл.") {
        return Some(Cow::Owned(format!(
            "{base} · {}",
            p(["выкл.", "off", "aus", "desact.", "désact."])
        )));
    }
    if let Some(rest) = s
        .strip_prefix("Сохранить пароль для ")
        .or_else(|| s.strip_prefix("Обновить пароль для "))
    {
        let update = s.starts_with("Обновить");
        let verb = if update {
            p(["Обновить", "Update", "Aktualisieren", "Actualizar", "Mettre à jour"])
        } else {
            p(["Сохранить", "Save", "Speichern", "Guardar", "Enregistrer"])
        };
        let rest_tr = rest.replace("(без логина)", &format!("({})", p(["без логина", "no username", "kein Benutzername", "sin usuario", "sans identifiant"])));
        return Some(Cow::Owned(match get() {
            Lang::Ru => s.into(),
            Lang::En => format!("{verb} password for {rest_tr}"),
            Lang::De => format!("Passwort für {rest_tr} {verb}?").replace("??", "?"),
            Lang::Es => format!("¿{verb} contraseña para {rest_tr}"),
            Lang::Fr => format!("{verb} le mot de passe pour {rest_tr}"),
        }));
    }
    if let Some(v) = s.strip_prefix("Частота кадров    ·    ") {
        let rest = tr(v);
        return Some(Cow::Owned(format!(
            "{}    ·    {rest}",
            p(["Частота кадров", "Refresh rate", "Bildrate", "Frecuencia", "Fréquence"])
        )));
    }
    if let Some(v) = s.strip_suffix(" пкс") {
        return Some(Cow::Owned(format!(
            "{v} {}",
            p(["пкс", "px", "px", "px", "px"])
        )));
    }
    if let Some(inner) = s.strip_prefix("Авто (").and_then(|r| r.strip_suffix(" Гц)")) {
        return Some(Cow::Owned(format!(
            "{} ({inner} {})",
            p(["Авто", "Auto", "Auto", "Auto", "Auto"]),
            p(["Гц", "Hz", "Hz", "Hz", "Hz"])
        )));
    }
    if let Some(v) = s.strip_suffix(" Гц") {
        return Some(Cow::Owned(format!(
            "{v} {}",
            p(["Гц", "Hz", "Hz", "Hz", "Hz"])
        )));
    }
    if let Some(v) = s.strip_prefix("Одновременно  ") {
        return Some(Cow::Owned(format!(
            "{}  {v}",
            p(["Одновременно", "Concurrent", "Gleichzeitig", "Simultáneas", "Simultanés"])
        )));
    }
    if let Some(v) = s.strip_prefix("Одновременно · ") {
        return Some(Cow::Owned(format!(
            "{} · {v}",
            p(["Одновременно", "Concurrent", "Gleichzeitig", "Simultáneas", "Simultanés"])
        )));
    }
    if let Some(v) = s.strip_suffix(" · Своя") {
        return Some(Cow::Owned(format!(
            "{v} · {}",
            p(["Своя", "Custom", "Eigene", "Propia", "Perso"])
        )));
    }
    if s.contains("Пропущено кадров  ") {
        let translated = s
            .replace("Пропущено кадров  ", &format!("{}  ", p(["Пропущено кадров", "Dropped frames", "Verworfene Frames", "Fotogramas perdidos", "Images perdues"])))
            .replace(" из ", &format!(" {} ", p(["из", "of", "von", "de", "sur"])));
        return Some(Cow::Owned(translated));
    }
    if let Some(rest) = s.strip_prefix("Фильтры Avello  ·  версия ") {
        if let Some((rev, st)) = rest.split_once("  ·  ") {
            let st_tr = tr(st);
            return Some(Cow::Owned(format!(
                "{}  ·  {} {rev}  ·  {st_tr}",
                p(["Фильтры Avello", "Avello filters", "Avello-Filter", "Filtros Avello", "Filtres Avello"]),
                p(["версия", "version", "Version", "versión", "version"])
            )));
        }
    }
    if s.contains("  ·  EasyList ") {
        let mut parts = s.splitn(2, "  ·  ");
        if let (Some(st), Some(rest)) = (parts.next(), parts.next()) {
            return Some(Cow::Owned(format!("{}  ·  {rest}", tr(st))));
        }
    }
    if s.contains("  ·  ") {
        let parts: Vec<String> = s.split("  ·  ").map(|part| tr(part).into_owned()).collect();
        let joined = parts.join("  ·  ");
        if joined != s {
            return Some(Cow::Owned(joined));
        }
    }
    if let Some(rest) = s.strip_suffix("/с") {
        let unit_replaced = rest
            .replace(" Б", &format!(" {}", p(["Б", "B", "B", "B", "o"])))
            .replace(" КБ", &format!(" {}", p(["КБ", "KB", "KB", "KB", "Ko"])))
            .replace(" МБ", &format!(" {}", p(["МБ", "MB", "MB", "MB", "Mo"])))
            .replace(" ГБ", &format!(" {}", p(["ГБ", "GB", "GB", "GB", "Go"])));
        return Some(Cow::Owned(format!("{unit_replaced}/{}", p(["с", "s", "s", "s", "s"]))));
    }
    None
}

pub fn weekday_upper(weekday: usize) -> &'static str {
    let w = weekday % 7;
    match get() {
        Lang::Ru => ["ВОСКРЕСЕНЬЕ", "ПОНЕДЕЛЬНИК", "ВТОРНИК", "СРЕДА", "ЧЕТВЕРГ", "ПЯТНИЦА", "СУББОТА"][w],
        Lang::En => ["SUNDAY", "MONDAY", "TUESDAY", "WEDNESDAY", "THURSDAY", "FRIDAY", "SATURDAY"][w],
        Lang::De => ["SONNTAG", "MONTAG", "DIENSTAG", "MITTWOCH", "DONNERSTAG", "FREITAG", "SAMSTAG"][w],
        Lang::Es => ["DOMINGO", "LUNES", "MARTES", "MIÉRCOLES", "JUEVES", "VIERNES", "SÁBADO"][w],
        Lang::Fr => ["DIMANCHE", "LUNDI", "MARDI", "MERCREDI", "JEUDI", "VENDREDI", "SAMEDI"][w],
    }
}

pub fn format_date(weekday: usize, day: u16, month: usize, uppercase: bool) -> String {
    let w = weekday % 7;
    let m = (month.saturating_sub(1)) % 12;
    let res = match get() {
        Lang::Ru => {
            const DAYS: [&str; 7] = ["Воскресенье", "Понедельник", "Вторник", "Среда", "Четверг", "Пятница", "Суббота"];
            const MONTHS: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
            format!("{}, {} {}", DAYS[w], day, MONTHS[m])
        }
        Lang::En => {
            const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
            const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
            format!("{}, {} {}", DAYS[w], MONTHS[m], day)
        }
        Lang::De => {
            const DAYS: [&str; 7] = ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"];
            const MONTHS: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
            format!("{}, {}. {}", DAYS[w], day, MONTHS[m])
        }
        Lang::Es => {
            const DAYS: [&str; 7] = ["Domingo", "Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado"];
            const MONTHS: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
            format!("{}, {} de {}", DAYS[w], day, MONTHS[m])
        }
        Lang::Fr => {
            const DAYS: [&str; 7] = ["Dimanche", "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi"];
            const MONTHS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
            format!("{}, {} {}", DAYS[w], day, MONTHS[m])
        }
    };
    if uppercase {
        res.to_uppercase()
    } else {
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_languages_translate_core_ui_and_preserve_shortcuts() {
        let prev = get();
        assert_eq!(tr("Настройки"), "Настройки");
        for lang in [Lang::En, Lang::De, Lang::Es, Lang::Fr] {
            set(lang);
            for key in [
                "Мой Avello",
                "Настройки",
                "Новая вкладка",
                "Галерея тем",
                "Редактор тем",
                "Язык интерфейса",
                "Перевести страницу…",
                "Показать оригинал",
                "Реклама · встроенные правила",
                "Открыть файл",
            ] {
                assert_ne!(tr(key), key, "missing translation for {key} in {lang:?}");
            }
            assert!(!tr("Перевести (Русский)").contains("Перевести"));
            assert!(!tr("Перевод · Китайский").contains("Перевод"));
            assert!(!tr("Переведено · Українська").contains("Переведено"));
            assert!(!tr("Вернуться к версии 2.1.0").contains("Вернуться"));
            assert!(!tr("Заблокировано · 5").contains("Заблокировано"));
            assert!(!tr("Частота кадров    ·    Авто").contains("Частота кадров"));
            assert!(!tr("Одновременно · 4").contains("Одновременно"));
            assert!(!tr("Сохранить пароль для github.com (без логина)?").contains("Сохранить"));
            assert!(!tr("v1.0 · MV3 · выкл.").contains("выкл."));
            assert!(!tr("Скрипт  ·  Реклама · встроенные правила").contains("Скрипт"));
            assert!(!tr("50%  ·  1.5 МБ/с").contains("МБ/с"));
            assert!(!tr("50%  ·  1.5 МБ/с  ·  12 s").contains("МБ/с"));
            assert!(!tr("Фильтры Avello  ·  версия 12  ·  Актуальны").contains("версия"));
            assert!(!tr("CustomTheme · Своя").contains("Своя"));
            assert!(!tr("Обновление Avello v2.2.1 проверено и готово к установке").contains("установке"));
            let menu = tr("✓  Закрыть вкладку\tCtrl+W");
            assert!(menu.starts_with("✓  ") && menu.ends_with("\tCtrl+W"));
            assert!(!format_date(1, 21, 12, false).contains("Понедельник"));
        }
        set(prev);
    }

    #[test]
    fn dictionary_has_no_empty_or_duplicate_translations() {
        let mut seen = std::collections::HashSet::new();
        for &(src, targets) in dict::ENTRIES {
            assert!(!src.is_empty());
            assert!(seen.insert(src), "duplicate dictionary key: {src}");
            for t in targets {
                assert!(!t.is_empty(), "empty translation for {src}");
            }
        }
    }
}
