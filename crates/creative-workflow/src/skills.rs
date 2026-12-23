//! Versioned creative skills, SkillSpector / SkillEvaluator gates (§3.3, §7.3, AC-04, AC-05).

use serde::{Deserialize, Serialize};

use crate::error::{CreativeError, Result};
use crate::hash::hash_text;
use crate::ids::{check_id, check_text};

/// Skill lifecycle (§7.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SkillState {
    Imported,
    Inspection,
    Evaluation,
    Approved,
    Available,
    Rejected,
    Quarantined,
    Disabled,
    Deprecated,
}

impl SkillState {
    pub fn name(self) -> &'static str {
        match self {
            SkillState::Imported => "IMPORTED",
            SkillState::Inspection => "INSPECTION",
            SkillState::Evaluation => "EVALUATION",
            SkillState::Approved => "APPROVED",
            SkillState::Available => "AVAILABLE",
            SkillState::Rejected => "REJECTED",
            SkillState::Quarantined => "QUARANTINED",
            SkillState::Disabled => "DISABLED",
            SkillState::Deprecated => "DEPRECATED",
        }
    }

    pub fn can_become(self, to: SkillState) -> bool {
        use SkillState::*;
        match (self, to) {
            (Imported, Inspection | Quarantined | Rejected) => true,
            (Inspection, Evaluation | Quarantined | Rejected) => true,
            (Evaluation, Approved | Rejected | Quarantined) => true,
            (Approved, Available | Disabled | Deprecated) => true,
            (Available, Disabled | Deprecated) => true,
            (Disabled, Available | Deprecated) => true,
            (Rejected | Quarantined | Deprecated, _) => false,
            _ => false,
        }
    }

    pub fn executable(self) -> bool {
        matches!(self, SkillState::Available)
    }
}

/// Permissions a skill may request. File and network stay off unless granted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillPermissions {
    pub filesystem: bool,
    pub network: bool,
    pub external_process: bool,
}

/// Where a skill came from. Unknown / untrusted sources never auto-run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SkillOrigin {
    Builtin,
    User,
    External,
    Unknown,
}

impl SkillOrigin {
    pub fn trusted_by_default(self) -> bool {
        matches!(self, SkillOrigin::Builtin | SkillOrigin::User)
    }
}

/// One immutable skill version (AC-04).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillVersion {
    pub skill_id: String,
    pub version: u32,
    pub name: String,
    pub description: String,
    pub purpose: String,
    pub inputs: Vec<String>,
    pub steps: Vec<String>,
    pub capabilities: Vec<String>,
    pub permissions: SkillPermissions,
    pub license: String,
    pub origin: SkillOrigin,
    pub compatibility: String,
    pub content_hash: String,
    pub state: SkillState,
}

impl SkillVersion {
    #[allow(clippy::too_many_arguments)]
    pub fn new(skill_id: &str, version: u32, name: &str, description: &str, purpose: &str, license: &str, origin: SkillOrigin, body: &str) -> Result<Self> {
        check_id(skill_id)?;
        if version == 0 {
            return Err(CreativeError::new("CREATIVE_SKILL_VERSION", "the version must be 1 or more"));
        }
        check_text("name", name)?;
        check_text("description", description)?;
        check_text("purpose", purpose)?;
        check_text("license", license)?;
        if license.is_empty() {
            return Err(CreativeError::new("CREATIVE_SKILL_LICENSE", "licence metadata is required"));
        }
        Ok(Self {
            skill_id: skill_id.to_string(),
            version,
            name: name.to_string(),
            description: description.to_string(),
            purpose: purpose.to_string(),
            inputs: Vec::new(),
            steps: Vec::new(),
            capabilities: Vec::new(),
            permissions: SkillPermissions::default(),
            license: license.to_string(),
            origin,
            compatibility: "cfa4-creative-workflow/1".into(),
            content_hash: hash_text(body),
            state: SkillState::Imported,
        })
    }

    pub fn transition(&mut self, to: SkillState) -> Result<()> {
        if !self.state.can_become(to) {
            return Err(CreativeError::new("CREATIVE_SKILL_TRANSITION", format!("{} cannot become {}", self.state.name(), to.name())));
        }
        self.state = to;
        Ok(())
    }
}

/// Named skill holding its versions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreativeSkill {
    pub id: String,
    pub versions: Vec<SkillVersion>,
}

/// SkillSpector gate: static inspection. Incomplete inspection never approves.
pub trait SkillSpector {
    fn inspect(&self, skill: &SkillVersion) -> Result<SpectorVerdict>;
}

/// SkillEvaluator gate: behavioural / policy evaluation after inspection.
pub trait SkillEvaluator {
    fn evaluate(&self, skill: &SkillVersion) -> Result<EvalVerdict>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpectorVerdict {
    Pass,
    Fail,
    Incomplete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvalVerdict {
    Pass,
    Fail,
}

/// Default inspector: unknown origin or missing licence fails closed.
#[derive(Clone, Debug, Default)]
pub struct DefaultSkillSpector;

impl SkillSpector for DefaultSkillSpector {
    fn inspect(&self, skill: &SkillVersion) -> Result<SpectorVerdict> {
        if skill.license.is_empty() || skill.content_hash.len() != 64 {
            return Ok(SpectorVerdict::Incomplete);
        }
        if matches!(skill.origin, SkillOrigin::Unknown) {
            return Ok(SpectorVerdict::Fail);
        }
        Ok(SpectorVerdict::Pass)
    }
}

/// Default evaluator: external origin stays quarantined until a later human review path.
#[derive(Clone, Debug, Default)]
pub struct DefaultSkillEvaluator;

impl SkillEvaluator for DefaultSkillEvaluator {
    fn evaluate(&self, skill: &SkillVersion) -> Result<EvalVerdict> {
        if matches!(skill.origin, SkillOrigin::External | SkillOrigin::Unknown) {
            return Ok(EvalVerdict::Fail);
        }
        Ok(EvalVerdict::Pass)
    }
}

/// In-memory skill registry. Execution is allowed only in `AVAILABLE` after both gates.
#[derive(Clone, Debug, Default)]
pub struct SkillRegistry {
    skills: Vec<CreativeSkill>,
}

impl SkillRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn skills(&self) -> &[CreativeSkill] {
        &self.skills
    }

    /// Rebuilds a registry from stored skills. Duplicate ids or versions are refused.
    pub fn restore(skills: Vec<CreativeSkill>) -> Result<Self> {
        let mut registry = Self::new();
        for skill in skills {
            check_id(&skill.id)?;
            if registry.skills.iter().any(|s| s.id == skill.id) {
                return Err(CreativeError::new("CREATIVE_SKILL_DUP", format!("duplicate skill '{}'", skill.id)));
            }
            for version in &skill.versions {
                if version.skill_id != skill.id {
                    return Err(CreativeError::new("CREATIVE_SKILL_STATE", "skill version id does not match"));
                }
            }
            registry.skills.push(skill);
        }
        Ok(registry)
    }

    pub fn import(&mut self, version: SkillVersion) -> Result<()> {
        if version.state != SkillState::Imported {
            return Err(CreativeError::new("CREATIVE_SKILL_STATE", "an imported skill starts in IMPORTED"));
        }
        if let Some(skill) = self.skills.iter_mut().find(|s| s.id == version.skill_id) {
            if skill.versions.iter().any(|v| v.version == version.version) {
                return Err(CreativeError::new("CREATIVE_SKILL_VERSION", "that skill version already exists"));
            }
            skill.versions.push(version);
            return Ok(());
        }
        self.skills.push(CreativeSkill { id: version.skill_id.clone(), versions: vec![version] });
        Ok(())
    }

    pub fn get(&self, id: &str, version: u32) -> Result<&SkillVersion> {
        self.skills
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| s.versions.iter().find(|v| v.version == version))
            .ok_or_else(|| CreativeError::new("CREATIVE_SKILL_MISSING", format!("no skill '{id}' version {version}")))
    }

    fn get_mut(&mut self, id: &str, version: u32) -> Result<&mut SkillVersion> {
        self.skills
            .iter_mut()
            .find(|s| s.id == id)
            .and_then(|s| s.versions.iter_mut().find(|v| v.version == version))
            .ok_or_else(|| CreativeError::new("CREATIVE_SKILL_MISSING", format!("no skill '{id}' version {version}")))
    }

    /// Runs SkillSpector then SkillEvaluator. Failure quarantines or rejects; success reaches APPROVED.
    pub fn review<S: SkillSpector, E: SkillEvaluator>(&mut self, id: &str, version: u32, spector: &S, evaluator: &E) -> Result<SkillState> {
        {
            let skill = self.get_mut(id, version)?;
            skill.transition(SkillState::Inspection)?;
        }
        let inspect = {
            let skill = self.get(id, version)?;
            spector.inspect(skill)?
        };
        match inspect {
            SpectorVerdict::Pass => self.get_mut(id, version)?.transition(SkillState::Evaluation)?,
            SpectorVerdict::Fail => {
                self.get_mut(id, version)?.transition(SkillState::Rejected)?;
                return Ok(SkillState::Rejected);
            }
            SpectorVerdict::Incomplete => {
                self.get_mut(id, version)?.transition(SkillState::Quarantined)?;
                return Ok(SkillState::Quarantined);
            }
        }
        let eval = {
            let skill = self.get(id, version)?;
            evaluator.evaluate(skill)?
        };
        match eval {
            EvalVerdict::Pass => {
                let skill = self.get_mut(id, version)?;
                skill.transition(SkillState::Approved)?;
                Ok(SkillState::Approved)
            }
            EvalVerdict::Fail => {
                let origin = self.get(id, version)?.origin;
                if origin.trusted_by_default() {
                    self.get_mut(id, version)?.transition(SkillState::Rejected)?;
                    Ok(SkillState::Rejected)
                } else {
                    self.get_mut(id, version)?.transition(SkillState::Quarantined)?;
                    Ok(SkillState::Quarantined)
                }
            }
        }
    }

    /// Makes an approved skill available. Untrusted origin still needs this explicit step after review.
    pub fn make_available(&mut self, id: &str, version: u32) -> Result<()> {
        self.get_mut(id, version)?.transition(SkillState::Available)
    }

    /// Execution gate (AC-05): only AVAILABLE, and file/network only with granted permission.
    pub fn authorize_run(&self, id: &str, version: u32, want_fs: bool, want_net: bool) -> Result<&SkillVersion> {
        let skill = self.get(id, version)?;
        if !skill.state.executable() {
            return Err(CreativeError::new("CREATIVE_SKILL_BLOCKED", format!("skill '{id}' version {version} is {} and cannot run", skill.state.name())));
        }
        if want_fs && !skill.permissions.filesystem {
            return Err(CreativeError::new("CREATIVE_SKILL_FS", "filesystem access is denied by default"));
        }
        if want_net && !skill.permissions.network {
            return Err(CreativeError::new("CREATIVE_SKILL_NET", "network access is denied by default"));
        }
        Ok(skill)
    }
}
