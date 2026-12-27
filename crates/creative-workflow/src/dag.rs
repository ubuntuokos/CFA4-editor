//! DAG dependency handling: cycle detection and topological scheduling (AC-02).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::error::{CreativeError, Result};
use crate::ids::MAX_STEPS;
use crate::step::WorkflowStep;

/// Returns a topological order of step ids, or an error if the graph has a cycle or a missing node.
pub fn topological_order(steps: &[WorkflowStep]) -> Result<Vec<String>> {
    if steps.len() > MAX_STEPS {
        return Err(CreativeError::new("CREATIVE_DAG_LIMIT", "too many steps"));
    }
    let mut ids = BTreeSet::new();
    for s in steps {
        if !ids.insert(s.id.clone()) {
            return Err(CreativeError::new("CREATIVE_DAG_DUP", format!("duplicate step id '{}'", s.id)));
        }
    }
    let mut indegree: BTreeMap<String, usize> = steps.iter().map(|s| (s.id.clone(), 0)).collect();
    let mut outgoing: BTreeMap<String, Vec<String>> = steps.iter().map(|s| (s.id.clone(), Vec::new())).collect();
    for s in steps {
        for dep in &s.depends_on {
            if !ids.contains(dep) {
                return Err(CreativeError::new("CREATIVE_DAG_MISSING", format!("step '{}' depends on missing '{}'", s.id, dep)));
            }
            if dep == &s.id {
                return Err(CreativeError::new("CREATIVE_DAG_CYCLE", format!("step '{}' depends on itself", s.id)));
            }
            if let Some(n) = indegree.get_mut(&s.id) {
                *n = n.saturating_add(1);
            }
            if let Some(list) = outgoing.get_mut(dep) {
                list.push(s.id.clone());
            }
        }
    }
    let mut ready: VecDeque<String> = indegree.iter().filter(|(_, n)| **n == 0).map(|(id, _)| id.clone()).collect();
    let mut order = Vec::with_capacity(steps.len());
    while let Some(id) = ready.pop_front() {
        order.push(id.clone());
        if let Some(nexts) = outgoing.get(&id) {
            for n in nexts {
                if let Some(d) = indegree.get_mut(n) {
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        ready.push_back(n.clone());
                    }
                }
            }
        }
    }
    if order.len() != steps.len() {
        return Err(CreativeError::new("CREATIVE_DAG_CYCLE", "the workflow graph contains a cycle"));
    }
    Ok(order)
}

/// True when adding `from -> to` (to depends on from) would create a cycle.
pub fn would_cycle(steps: &[WorkflowStep], from: &str, to: &str) -> Result<bool> {
    if from == to {
        return Ok(true);
    }
    let mut probe = steps.to_vec();
    let Some(step) = probe.iter_mut().find(|s| s.id == to) else {
        return Err(CreativeError::new("CREATIVE_DAG_MISSING", format!("no step '{to}'")));
    };
    if !step.depends_on.iter().any(|d| d == from) {
        step.depends_on.push(from.to_string());
    }
    Ok(topological_order(&probe).is_err())
}
