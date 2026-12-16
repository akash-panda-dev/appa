//! Labs › Meeting events for other apps strings: the Labs card title and
//! summary.
//!
//! Not yet reviewed by native speakers, like their neighbouring tables.

/// Columns: Polish, Chinese (Simplified), Japanese, German, Spanish, Ukrainian.
#[rustfmt::skip]
pub(super) const TRANSLATIONS: &[(&str, [&str; 6])] = &[
    ("Meeting events for other apps", ["Zdarzenia spotkań dla innych aplikacji", "供其他应用使用的会议事件", "他のアプリ向けの会議イベント", "Meeting-Ereignisse für andere Apps", "Eventos de reuniones para otras apps", "Події зустрічей для інших застосунків"]),
    ("Let apps on this computer see which meeting Appa is recording and when it starts, stops, or fails", ["Pozwól aplikacjom na tym komputerze widzieć, które spotkanie nagrywa Appa oraz kiedy się zaczyna, kończy lub nie udaje", "让此电脑上的应用查看 Appa 正在录制哪个会议，以及它何时开始、停止或失败", "このコンピュータ上のアプリが、Appa が録音中の会議と、その開始・停止・失敗のタイミングを確認できるようにします", "Lässt Apps auf diesem Computer sehen, welches Meeting Appa aufnimmt und wann es startet, stoppt oder fehlschlägt", "Permite que las apps de este equipo vean qué reunión graba Appa y cuándo empieza, se detiene o falla", "Дозволяє застосункам на цьому комп'ютері бачити, яку зустріч записує Appa і коли вона починається, зупиняється або завершується з помилкою"]),
];

pub(super) const FRENCH: &[(&str, &str)] = &[
    (
        "Meeting events for other apps",
        "Événements de réunion pour d'autres apps",
    ),
    (
        "Let apps on this computer see which meeting Appa is recording and when it starts, stops, or fails",
        "Permettez aux apps de cet ordinateur de voir quelle réunion Appa enregistre, et quand elle démarre, s'arrête ou échoue",
    ),
];

pub(super) const PORTUGUESE: &[(&str, &str)] = &[
    (
        "Meeting events for other apps",
        "Eventos de reunião para outros apps",
    ),
    (
        "Let apps on this computer see which meeting Appa is recording and when it starts, stops, or fails",
        "Permite que apps neste computador vejam qual reunião o Appa está gravando e quando ela começa, para ou falha",
    ),
];

pub(super) const RUSSIAN: &[(&str, &str)] = &[
    (
        "Meeting events for other apps",
        "События встреч для других приложений",
    ),
    (
        "Let apps on this computer see which meeting Appa is recording and when it starts, stops, or fails",
        "Позволяет приложениям на этом компьютере видеть, какую встречу записывает Appa и когда она начинается, останавливается или завершается ошибкой",
    ),
];

pub(super) const HUNGARIAN: &[(&str, &str)] = &[
    (
        "Meeting events for other apps",
        "Megbeszélés-események más alkalmazásoknak",
    ),
    (
        "Let apps on this computer see which meeting Appa is recording and when it starts, stops, or fails",
        "A számítógép alkalmazásai láthatják, melyik megbeszélést rögzíti az Appa, és mikor indul, áll le vagy hiúsul meg",
    ),
];

pub(super) const TURKISH: &[(&str, &str)] = &[
    (
        "Meeting events for other apps",
        "Diğer uygulamalar için toplantı olayları",
    ),
    (
        "Let apps on this computer see which meeting Appa is recording and when it starts, stops, or fails",
        "Bu bilgisayardaki uygulamaların Appa'nın hangi toplantıyı kaydettiğini ve ne zaman başladığını, durduğunu veya başarısız olduğunu görmesini sağlayın",
    ),
];
