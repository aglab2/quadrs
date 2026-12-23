use quad64_sm64::{LevelInfo, ObjectKind, RomMetadata, RomSession, ServiceError, ServiceResult};
use std::path::Path;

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
    revision: u64,
}

impl RomService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open<P: AsRef<Path>>(&mut self, path: P) -> ServiceResult<RomMetadata> {
        let session = RomSession::open(path)?;
        self.touch();
        Ok(self.session.insert(session).metadata())
    }

    pub fn open_bytes(&mut self, data: Vec<u8>) -> ServiceResult<RomMetadata> {
        let session = RomSession::from_bytes(data)?;
        self.touch();
        Ok(self.session.insert(session).metadata())
    }

    pub fn close(&mut self) -> Option<RomSession> {
        self.touch();
        self.session.take()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn touch(&mut self) {
        self.revision += 1;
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

    pub fn levels(&self) -> Vec<LevelInfo> {
        self.session
            .as_ref()
            .map_or_else(Vec::new, RomSession::list_levels)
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

    pub fn load_level(&mut self, level_id: u16) -> ServiceResult<()> {
        let session = self.session.as_mut().ok_or(ServiceError::NoLevelLoaded)?;
        session.switch_level(level_id)?;
        self.touch();
        Ok(())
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
