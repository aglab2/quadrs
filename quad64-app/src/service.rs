use quad64_sm64::{LevelInfo, ObjectKind, RomMetadata, RomSession, ServiceError, ServiceResult};
use std::path::Path;

const MAIN_COURSES: std::ops::RangeInclusive<u8> = 1..=15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaSummary {
    pub level_id: u16,
    pub area_id: u8,
    pub regular_objects: usize,
    pub macro_objects: usize,
    pub special_objects: usize,
    pub warps: usize,
}

#[derive(Default)]
pub struct RomService {
    session: Option<RomSession>,
}

impl RomService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open<P: AsRef<Path>>(&mut self, path: P) -> ServiceResult<RomMetadata> {
        let session = RomSession::open(path)?;
        Ok(self.session.insert(session).metadata())
    }

    pub fn open_bytes(&mut self, data: Vec<u8>) -> ServiceResult<RomMetadata> {
        let session = RomSession::from_bytes(data)?;
        Ok(self.session.insert(session).metadata())
    }

    pub fn close(&mut self) -> Option<RomSession> {
        self.session.take()
    }

    pub fn is_loaded(&self) -> bool {
        self.session.is_some()
    }

    pub fn is_dirty(&self) -> bool {
        self.session.as_ref().is_some_and(RomSession::is_dirty)
    }

    pub fn session(&self) -> Option<&RomSession> {
        self.session.as_ref()
    }

    pub fn session_mut(&mut self) -> Option<&mut RomSession> {
        self.session.as_mut()
    }

    pub fn metadata(&self) -> Option<RomMetadata> {
        self.session.as_ref().map(RomSession::metadata)
    }

    pub fn levels(&self) -> &[LevelInfo] {
        self.session.as_ref().map_or(&[], RomSession::list_levels)
    }

    pub fn current_level_id(&self) -> Option<u16> {
        Some(self.session.as_ref()?.level().ok()?.level_id())
    }

    pub fn current_area_id(&self) -> Option<u8> {
        self.session.as_ref()?.current_area_id().ok()
    }

    pub fn area_ids(&self) -> Vec<u8> {
        self.session
            .as_ref()
            .and_then(|s| s.level().ok())
            .map_or_else(Vec::new, |l| l.area_ids())
    }

    pub fn current_course(&self) -> Option<u8> {
        let level = self.current_level_id()?;
        self.levels().iter().find(|l| l.level_id == level)?.course
    }

    pub fn has_acts(&self) -> bool {
        self.current_course()
            .is_some_and(|course| MAIN_COURSES.contains(&course))
    }

    pub fn game_act(&self, selected: Option<u8>) -> u8 {
        match self.current_course() {
            Some(_) if self.has_acts() => selected.unwrap_or(1),
            Some(course) if course > 0 => 1,
            _ => 0,
        }
    }

    pub fn load_level(&mut self, level_id: u16) -> ServiceResult<()> {
        let session = self.session.as_mut().ok_or(ServiceError::NoLevelLoaded)?;
        session.switch_level(level_id).map(drop)
    }

    pub fn load_area(&mut self, area_id: u8) -> ServiceResult<()> {
        let session = self.session.as_mut().ok_or(ServiceError::NoLevelLoaded)?;
        session.load_area(area_id).map(drop)
    }

    pub fn area_summary(&self) -> ServiceResult<AreaSummary> {
        let session = self.session.as_ref().ok_or(ServiceError::NoLevelLoaded)?;
        let level = session.level()?;
        let area_id = level.current_area_id();
        let objects = session.list_objects(area_id)?;
        let count = |kind| objects.iter().filter(|e| e.id.kind == kind).count();
        Ok(AreaSummary {
            level_id: level.level_id(),
            area_id,
            regular_objects: count(ObjectKind::Regular),
            macro_objects: count(ObjectKind::Macro),
            special_objects: count(ObjectKind::Special),
            warps: session.list_warps(area_id)?.len(),
        })
    }
}
