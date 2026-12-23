use crate::service::RomService;
use quad64_sm64::{
    DumpObject, DumpObjectSort, DumpOptions, GeoSource, RomSession, ScriptDump, ScriptKind,
    ServiceError, ServiceResult,
};
use std::ops::Range;

pub const NO_SCRIPT: &str = "<No script found>";
pub const UNREADABLE_LIST: &str = "<Error 80>";
pub const UNREADABLE_LIST_TEXT: &str = "Error: Quad64 cannot read display lists from segment 0.";

pub const DUMP_KINDS: [ScriptKind; 4] = [
    ScriptKind::LevelScript,
    ScriptKind::GeoLayout,
    ScriptKind::Fast3D,
    ScriptKind::Behavior,
];

pub fn kind_label(kind: ScriptKind) -> &'static str {
    match kind {
        ScriptKind::LevelScript => "LevelScript",
        ScriptKind::GeoLayout => "GeoLayout",
        ScriptKind::Fast3D => "Fast3D",
        ScriptKind::Behavior => "Behavior",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DumpSection {
    #[default]
    Level,
    Objects,
}

impl DumpSection {
    pub const ALL: [Self; 2] = [Self::Level, Self::Objects];

    pub fn label(self) -> &'static str {
        match self {
            Self::Level => "Level",
            Self::Objects => "Objects",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DumpText {
    text: String,
    lines: Vec<Range<usize>>,
    longest: usize,
}

impl DumpText {
    fn new(text: String) -> Self {
        let mut lines = Vec::new();
        let mut start = 0;
        for line in text.split_inclusive('\n') {
            lines.push(start..start + line.trim_end_matches('\n').len());
            start += line.len();
        }
        let longest = lines.iter().map(ExactSizeIterator::len).max().unwrap_or(0);
        Self {
            text,
            lines,
            longest,
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, index: usize) -> &str {
        self.lines
            .get(index)
            .map_or("", |range| &self.text[range.clone()])
    }

    pub fn longest_line(&self) -> usize {
        self.longest
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Loaded {
    revision: u64,
    level_id: u16,
    app_area: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TextKey {
    revision: u64,
    kind: ScriptKind,
    source: Option<GeoSource>,
    behavior: Option<u32>,
    display_list: usize,
    options: DumpOptions,
}

#[derive(Debug)]
pub struct ScriptDumpState {
    pub section: DumpSection,
    pub area_id: u8,
    pub display_list: usize,
    pub options: DumpOptions,
    pub word_wrap: bool,
    level_kind: ScriptKind,
    object_kind: ScriptKind,
    object: usize,
    sort: DumpObjectSort,
    objects: Vec<DumpObject>,
    display_lists: Vec<String>,
    lists_of: Option<(u64, Option<GeoSource>)>,
    loaded: Option<Loaded>,
    text_key: Option<TextKey>,
    text: DumpText,
    renders: usize,
}

impl Default for ScriptDumpState {
    fn default() -> Self {
        Self {
            section: DumpSection::default(),
            area_id: 0,
            display_list: 0,
            options: DumpOptions::default(),
            word_wrap: false,
            level_kind: ScriptKind::LevelScript,
            object_kind: ScriptKind::GeoLayout,
            object: 0,
            sort: DumpObjectSort::default(),
            objects: Vec::new(),
            display_lists: Vec::new(),
            lists_of: None,
            loaded: None,
            text_key: None,
            text: DumpText::default(),
            renders: 0,
        }
    }
}

fn sorted_objects(session: &RomSession, sort: DumpObjectSort) -> ServiceResult<Vec<DumpObject>> {
    let mut objects = session.dump_objects()?;
    if sort != DumpObjectSort::Name {
        session.sort_dump_objects(&mut objects, sort)?;
    }
    Ok(objects)
}

fn display_list_labels(session: &RomSession, source: GeoSource) -> Vec<String> {
    session
        .level()
        .ok()
        .and_then(|l| l.model(source))
        .map_or_else(Vec::new, |m| {
            m.display_lists
                .iter()
                .map(|d| match d.display_list.nodes.first() {
                    Some(n) => format!("{:08X}", n.seg_address),
                    None => UNREADABLE_LIST.into(),
                })
                .collect()
        })
}

fn render(dump: ServiceResult<ScriptDump>, kind: ScriptKind, options: &DumpOptions) -> String {
    match dump {
        Ok(d) if d.entries.is_empty() => match kind {
            ScriptKind::Fast3D => UNREADABLE_LIST_TEXT.into(),
            ScriptKind::Behavior => String::new(),
            _ => NO_SCRIPT.into(),
        },
        Ok(d) => d.render(options),
        Err(ServiceError::ScriptNotFound(_)) => NO_SCRIPT.into(),
        Err(e) => format!("Error: {e}"),
    }
}

impl ScriptDumpState {
    pub fn kind(&self) -> ScriptKind {
        match self.section {
            DumpSection::Level => self.level_kind,
            DumpSection::Objects => self.object_kind,
        }
    }

    pub fn select_kind(&mut self, kind: ScriptKind) {
        match kind {
            ScriptKind::LevelScript => self.section = DumpSection::Level,
            ScriptKind::Behavior => self.section = DumpSection::Objects,
            ScriptKind::GeoLayout | ScriptKind::Fast3D => {}
        }
        match self.section {
            DumpSection::Level => self.level_kind = kind,
            DumpSection::Objects => self.object_kind = kind,
        }
        self.display_list = 0;
    }

    pub fn select_section(&mut self, section: DumpSection) {
        if self.section != section {
            self.section = section;
            self.display_list = 0;
        }
    }

    pub fn select_area(&mut self, area_id: u8) {
        self.area_id = area_id;
        self.display_list = 0;
    }

    pub fn objects(&self) -> &[DumpObject] {
        &self.objects
    }

    pub fn object_index(&self) -> usize {
        self.object
    }

    pub fn select_object(&mut self, index: usize) {
        self.object = index;
        self.display_list = 0;
    }

    pub fn sort(&self) -> DumpObjectSort {
        self.sort
    }

    pub fn sort_by(&mut self, service: &RomService, sort: DumpObjectSort) {
        self.sort = sort;
        let selected = self.objects.get(self.object).cloned();
        if let Some(session) = service.session()
            && session.sort_dump_objects(&mut self.objects, sort).is_ok()
        {
            self.restore_object(selected);
        }
    }

    fn restore_object(&mut self, selected: Option<DumpObject>) {
        let found = selected.and_then(|s| self.objects.iter().position(|o| *o == s));
        match found {
            Some(index) => self.object = index,
            None => self.select_object(0),
        }
    }

    pub fn display_lists(&self) -> &[String] {
        &self.display_lists
    }

    pub fn text(&self) -> &DumpText {
        &self.text
    }

    pub fn render_count(&self) -> usize {
        self.renders
    }

    fn source(&self) -> Option<GeoSource> {
        match self.section {
            DumpSection::Level => Some(GeoSource::Area(self.area_id)),
            DumpSection::Objects => self
                .objects
                .get(self.object)
                .map(|o| GeoSource::Model(o.model_id)),
        }
    }

    fn unload(&mut self) {
        *self = Self {
            section: self.section,
            level_kind: self.level_kind,
            object_kind: self.object_kind,
            options: self.options,
            word_wrap: self.word_wrap,
            sort: self.sort,
            renders: self.renders,
            ..Self::default()
        };
    }

    pub fn sync(&mut self, service: &RomService) -> bool {
        let Some((session, level)) = service.session().and_then(|s| Some((s, s.level().ok()?)))
        else {
            if self.loaded.is_some() {
                self.unload();
            }
            return false;
        };
        let now = Loaded {
            revision: session.revision(),
            level_id: level.level_id(),
            app_area: level.current_area_id(),
        };
        if self.loaded.as_ref() != Some(&now) {
            let before = self.loaded.take();
            if before.as_ref().map(|b| (b.level_id, b.app_area))
                != Some((now.level_id, now.app_area))
            {
                self.select_area(now.app_area);
            }
            if before.is_none_or(|b| b.revision != now.revision) {
                let selected = self.objects.get(self.object).cloned();
                self.objects = sorted_objects(session, self.sort).unwrap_or_default();
                self.restore_object(selected);
            }
            self.loaded = Some(now.clone());
        }

        let kind = self.kind();
        let source = match kind {
            ScriptKind::GeoLayout | ScriptKind::Fast3D => self.source(),
            ScriptKind::LevelScript | ScriptKind::Behavior => None,
        };
        let lists_of = (now.revision, source.filter(|_| kind == ScriptKind::Fast3D));
        if self.lists_of != Some(lists_of) {
            self.display_lists = lists_of
                .1
                .map_or_else(Vec::new, |s| display_list_labels(session, s));
            self.lists_of = Some(lists_of);
        }
        self.display_list = self
            .display_list
            .min(self.display_lists.len().saturating_sub(1));

        let behavior = self
            .objects
            .get(self.object)
            .filter(|_| kind == ScriptKind::Behavior)
            .map(|o| o.behavior);
        let key = TextKey {
            revision: now.revision,
            kind,
            source,
            behavior,
            display_list: self.display_list,
            options: self.options,
        };
        if self.text_key.as_ref() != Some(&key) {
            let missing = || ServiceError::ScriptNotFound(kind_label(kind).into());
            let dump = match kind {
                ScriptKind::LevelScript => session.dump_levelscript(),
                ScriptKind::GeoLayout => source
                    .ok_or_else(missing)
                    .and_then(|s| session.dump_geolayout(s)),
                ScriptKind::Fast3D => source
                    .ok_or_else(missing)
                    .and_then(|s| session.dump_fast3d(s, self.display_list)),
                ScriptKind::Behavior => behavior
                    .ok_or_else(missing)
                    .and_then(|b| session.dump_behavior(b)),
            };
            self.text = DumpText::new(render(dump, kind, &self.options));
            self.text_key = Some(key);
            self.renders += 1;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_split_into_lines() {
        let t = DumpText::new("ab\n\nlonger\n".into());
        assert_eq!(t.line_count(), 3);
        assert_eq!([t.line(0), t.line(1), t.line(2)], ["ab", "", "longer"]);
        assert_eq!(t.line(3), "");
        assert_eq!(t.longest_line(), 6);
        assert_eq!(DumpText::new(NO_SCRIPT.into()).line(0), NO_SCRIPT);
        assert_eq!(DumpText::new(String::new()).line_count(), 0);
    }

    #[test]
    fn kinds_switch_section_and_are_remembered() {
        let mut s = ScriptDumpState::default();
        assert_eq!(s.kind(), ScriptKind::LevelScript);
        s.select_kind(ScriptKind::Fast3D);
        assert_eq!(s.section, DumpSection::Level);
        s.select_kind(ScriptKind::Behavior);
        assert_eq!(s.section, DumpSection::Objects);
        s.select_section(DumpSection::Level);
        assert_eq!(s.kind(), ScriptKind::Fast3D);
        s.select_section(DumpSection::Objects);
        assert_eq!(s.kind(), ScriptKind::Behavior);
        s.select_kind(ScriptKind::LevelScript);
        assert_eq!(s.section, DumpSection::Level);
        assert!(!s.sync(&RomService::new()));
        assert_eq!(s.text().as_str(), "");
    }
}
