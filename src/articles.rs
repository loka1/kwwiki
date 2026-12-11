//! Demo article list for the articles page.

use std::sync::LazyLock;

pub struct Article {
    pub title: &'static str,
    pub creator: &'static str,
    pub created: &'static str,
    pub bytes: i64,
    pub edits: i64,
    pub refs: i64,
}

pub const PAGE_SIZE: usize = 8;

const TITLES: [&str; 30] = [
    "الذكاء الاصطناعي التوليدي",
    "تعلم الآلة",
    "شبكات الخصومة التوليدية",
    "معالجة اللغة الطبيعية",
    "اقتصاد المعرفة",
    "التجارة الإلكترونية",
    "الأمن السيبراني",
    "الحوسبة السحابية",
    "إنترنت الأشياء",
    "الروبوتات الصناعية",
    "الصحة الرقمية",
    "الطب الدقيق",
    "اللقاحات",
    "الصحة النفسية",
    "الطاقة المتجددة",
    "تغير المناخ",
    "الاستدامة البيئية",
    "إعادة التدوير",
    "الاقتصاد الدائري",
    "أسواق المال",
    "التضخم",
    "ريادة الأعمال",
    "السلوك التنظيمي",
    "إدارة المشاريع",
    "كرة القدم النسائية",
    "الرياضات الإلكترونية",
    "التاريخ الرقمي",
    "المتاحف الافتراضية",
    "الصحافة الاستقصائية",
    "حرية المعلومات",
];

const CREATORS: [&str; 10] = [
    "Mr. Ibrahem",
    "DERDAKI ILIAS",
    "Basyony",
    "Essaidib2",
    "Rawan",
    "Tut20",
    "Saleh-897",
    "Huthayfah Halabiyeh",
    "Sabros514",
    "Ghada Badawi",
];

static ARTICLES: LazyLock<Vec<Article>> = LazyLock::new(|| {
    TITLES
        .iter()
        .enumerate()
        .map(|(i, title)| {
            let i = i as i64;
            Article {
                title,
                creator: CREATORS[(i as usize) % CREATORS.len()],
                created: if i % 2 == 0 {
                    "2026-12-10"
                } else {
                    "2026-12-11"
                },
                bytes: 4000 + (i * 1373) % 12000,
                edits: 1 + (i * 7) % 12,
                refs: 3 + (i * 5) % 15,
            }
        })
        .collect()
});

pub fn all() -> &'static [Article] {
    &ARTICLES
}

pub fn creators() -> &'static [&'static str] {
    &CREATORS
}
