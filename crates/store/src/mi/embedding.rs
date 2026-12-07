//! Embedding models and vector search in the `mi` schema (PG-4, CFA4-TASKSTORE-PG-001 §4).
//!
//! * A vector always belongs to the embedding model that made it (`mi.embedding_model`, the
//!   weight hash of the model). A search names one model, so vectors of different models are never
//!   mixed, and a new model's vectors are new rows next to the old model's.
//! * Each model has its own partial HNSW index (`WHERE model_id = …`, cast to the model's
//!   dimension), because an index handles one dimension only. A model with `halfvec` storage casts
//!   to `halfvec` in the index and in its queries; the table keeps full precision.
//! * Only the active generation of an asset is searched (AC-09).
//! * Without pgvector every method that needs vectors returns [`StoreError::VectorUnavailable`];
//!   registering a model and everything else in `mi` keeps working.
//!
//! Distances are pgvector's: smaller is nearer; for `ip` (`<#>`) that is the negative inner
//! product. A distance is a ranking, not a probability.

use serde::{Deserialize, Serialize};
use tokio_postgres::Row;

use super::MiStore;
use crate::{StoreError, VECTOR_HINT, check_sha256, check_text, check_uuid, role};

/// A batch of vectors larger than this is refused, so one call cannot hold unbounded memory.
const MAX_BATCH: usize = 1_000;
/// At most this many hits come back from a search.
const MAX_HITS: usize = 1_000;
/// `vector` HNSW limit, and `halfvec` HNSW limit (pgvector 0.8).
const MAX_DIMS_VECTOR: u32 = 2_000;
const MAX_DIMS_HALFVEC: u32 = 4_000;
/// The memory the index build may use (`maintenance_work_mem`, MiB): set by the caller from the
/// resource manager's frame, bounded here.
const MIN_BUILD_MIB: u32 = 16;
const MAX_BUILD_MIB: u32 = 8_192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Metric {
    Cosine,
    L2,
    Ip,
}

impl Metric {
    fn as_str(self) -> &'static str {
        match self {
            Metric::Cosine => "cosine",
            Metric::L2 => "l2",
            Metric::Ip => "ip",
        }
    }
    fn parse(text: &str) -> Option<Self> {
        match text {
            "cosine" => Some(Metric::Cosine),
            "l2" => Some(Metric::L2),
            "ip" => Some(Metric::Ip),
            _ => None,
        }
    }
    fn operator(self) -> &'static str {
        match self {
            Metric::Cosine => "<=>",
            Metric::L2 => "<->",
            Metric::Ip => "<#>",
        }
    }
    fn ops_suffix(self) -> &'static str {
        match self {
            Metric::Cosine => "cosine_ops",
            Metric::L2 => "l2_ops",
            Metric::Ip => "ip_ops",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Storage {
    Vector,
    Halfvec,
}

impl Storage {
    fn as_str(self) -> &'static str {
        match self {
            Storage::Vector => "vector",
            Storage::Halfvec => "halfvec",
        }
    }
    fn parse(text: &str) -> Option<Self> {
        match text {
            "vector" => Some(Storage::Vector),
            "halfvec" => Some(Storage::Halfvec),
            _ => None,
        }
    }
    fn max_dims(self) -> u32 {
        match self {
            Storage::Vector => MAX_DIMS_VECTOR,
            Storage::Halfvec => MAX_DIMS_HALFVEC,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modality {
    Image,
    Text,
    Audio,
}

impl Modality {
    fn as_str(self) -> &'static str {
        match self {
            Modality::Image => "image",
            Modality::Text => "text",
            Modality::Audio => "audio",
        }
    }
    fn parse(text: &str) -> Option<Self> {
        match text {
            "image" => Some(Modality::Image),
            "text" => Some(Modality::Text),
            "audio" => Some(Modality::Audio),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingModel {
    pub id: String,
    pub implementation: String,
    /// SHA-256 of the weights (`ai.model` by value).
    pub weight_sha256: String,
    pub dims: u32,
    pub metric: Metric,
    pub storage: Storage,
    pub modality: Modality,
    /// The partial HNSW index, once built.
    pub index_name: Option<String>,
    /// `new`, `indexing`, `ready` or `failed`.
    pub state: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingHit {
    pub segment_id: String,
    pub distance: f64,
}

const MODEL_COLS: &str = "id::text AS id, implementation, weight_sha256, dims, metric, storage, modality, index_name, state";

fn model_from(row: &Row) -> Result<EmbeddingModel, StoreError> {
    let id: String = row.try_get("id").map_err(StoreError::postgres)?;
    let bad = |e: &dyn std::fmt::Display| StoreError::Corrupt { id: id.clone(), detail: e.to_string() };
    let dims: i32 = row.try_get("dims").map_err(|e| bad(&e))?;
    let metric: String = row.try_get("metric").map_err(|e| bad(&e))?;
    let storage: String = row.try_get("storage").map_err(|e| bad(&e))?;
    let modality: String = row.try_get("modality").map_err(|e| bad(&e))?;
    Ok(EmbeddingModel {
        implementation: row.try_get("implementation").map_err(|e| bad(&e))?,
        weight_sha256: row.try_get("weight_sha256").map_err(|e| bad(&e))?,
        dims: u32::try_from(dims).map_err(|e| bad(&e))?,
        metric: Metric::parse(&metric).ok_or_else(|| bad(&format!("unknown metric {metric}")))?,
        storage: Storage::parse(&storage).ok_or_else(|| bad(&format!("unknown storage {storage}")))?,
        modality: Modality::parse(&modality).ok_or_else(|| bad(&format!("unknown modality {modality}")))?,
        index_name: row.try_get("index_name").map_err(|e| bad(&e))?,
        state: row.try_get("state").map_err(|e| bad(&e))?,
        id,
    })
}

fn query_err(detail: impl Into<String>) -> StoreError {
    StoreError::Query { detail: detail.into() }
}

/// The text form pgvector reads: `[0.1,0.2]`. Every value must be finite (NaN and infinity are
/// refused by pgvector, and a hostile model output is not trusted).
fn vector_literal(values: &[f32], dims: u32) -> Result<String, StoreError> {
    if usize::try_from(dims).ok() != Some(values.len()) {
        return Err(query_err(format!("the vector has {} dimensions, the model has {dims}", values.len())));
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err(query_err("a vector value is not finite"));
    }
    let mut text = String::with_capacity(values.len() * 12 + 2);
    text.push('[');
    for (i, v) in values.iter().enumerate() {
        if i > 0 {
            text.push(',');
        }
        text.push_str(&v.to_string());
    }
    text.push(']');
    Ok(text)
}

/// The SQL cast of a model's vectors, e.g. `halfvec(768)`; both parts come from checked values.
fn cast_type(model: &EmbeddingModel) -> String {
    format!("public.{}({})", model.storage.as_str(), model.dims)
}

fn index_name_for(model_id: &str) -> String {
    format!("emb_{}", model_id.replace('-', "").to_ascii_lowercase())
}

impl MiStore {
    /// Register an embedding model, or return the registered one: the same implementation, weight
    /// hash and modality is the same model, and the id given here is ignored then. The dimension,
    /// metric and storage of a registered model never change; a different dimension is a different
    /// model (another weight hash). Works without pgvector.
    pub async fn register_embedding_model(
        &self,
        id: &str,
        implementation: &str,
        weight_sha256: &str,
        dims: u32,
        metric: Metric,
        storage: Storage,
        modality: Modality,
    ) -> Result<EmbeddingModel, StoreError> {
        check_uuid("model id", id)?;
        check_text("implementation", implementation, 1, 128)?;
        check_sha256("weight hash", weight_sha256)?;
        if dims == 0 || dims > storage.max_dims() {
            return Err(query_err(format!("{} supports 1..={} dimensions for an HNSW index", storage.as_str(), storage.max_dims())));
        }
        let dims_db = i32::try_from(dims).map_err(|_| query_err("dimension is too large"))?;
        let client = self.store.client().await?;
        let sql = format!(
            "INSERT INTO mi.embedding_model (id, implementation, weight_sha256, dims, metric, storage, modality, state) \
             VALUES ($1::text::uuid, $2, $3, $4, $5, $6, $7, 'new') \
             ON CONFLICT (implementation, weight_sha256, modality) DO UPDATE SET implementation = EXCLUDED.implementation \
             RETURNING {MODEL_COLS}"
        );
        let row = client
            .query_one(&sql, &[&id, &implementation, &weight_sha256, &dims_db, &metric.as_str(), &storage.as_str(), &modality.as_str()])
            .await
            .map_err(StoreError::postgres)?;
        model_from(&row)
    }

    pub async fn embedding_model(&self, id: &str) -> Result<Option<EmbeddingModel>, StoreError> {
        check_uuid("model id", id)?;
        let client = self.store.client().await?;
        let sql = format!("SELECT {MODEL_COLS} FROM mi.embedding_model WHERE id = $1::text::uuid");
        client.query_opt(&sql, &[&id]).await.map_err(StoreError::postgres)?.map(|row| model_from(&row)).transpose()
    }

    /// Whether the vector table exists (pgvector is installed and the migration created it).
    pub async fn vectors_available(&self) -> Result<bool, StoreError> {
        let client = self.store.client().await?;
        vectors_present(&client).await
    }

    /// Store vectors for segments, one per segment and model; a segment's vector for the model is
    /// replaced when it is written again. The whole batch is checked first and written in one
    /// transaction. Needs the segments to exist.
    pub async fn put_embeddings(&self, model_id: &str, items: &[(String, Vec<f32>)]) -> Result<usize, StoreError> {
        check_uuid("model id", model_id)?;
        if items.len() > MAX_BATCH {
            return Err(query_err(format!("a batch holds at most {MAX_BATCH} vectors")));
        }
        let model = self.embedding_model(model_id).await?.ok_or_else(|| query_err("unknown embedding model"))?;
        let mut rows = Vec::with_capacity(items.len());
        for (segment, values) in items {
            check_uuid("segment id", segment)?;
            rows.push((segment.as_str(), vector_literal(values, model.dims)?));
        }
        let mut client = self.store.client().await?;
        require_vectors(&client).await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        let ty = cast_type(&model);
        let sql = format!(
            "INSERT INTO mi.embedding (segment_id, model_id, vec) VALUES ($1::text::uuid, $2::text::uuid, $3::text::{ty}::public.vector) \
             ON CONFLICT (segment_id, model_id) DO UPDATE SET vec = EXCLUDED.vec, created_at = now()"
        );
        let stmt = tx.prepare(&sql).await.map_err(StoreError::postgres)?;
        for (segment, literal) in &rows {
            tx.execute(&stmt, &[segment, &model_id, literal]).await.map_err(StoreError::postgres)?;
        }
        tx.execute("UPDATE mi.embedding_model SET state = 'indexing' WHERE id = $1::text::uuid AND state = 'new'", &[&model_id])
            .await
            .map_err(StoreError::postgres)?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(rows.len())
    }

    /// Build the model's partial HNSW index (idempotent) and mark the model `ready`.
    /// `build_mib` is the memory the build may use (`maintenance_work_mem`): the caller takes it
    /// from the resource manager's frame; the 16 GB minimum machine must not run out of memory.
    pub async fn build_model_index(&self, model_id: &str, build_mib: u32) -> Result<EmbeddingModel, StoreError> {
        check_uuid("model id", model_id)?;
        if !(MIN_BUILD_MIB..=MAX_BUILD_MIB).contains(&build_mib) {
            return Err(query_err(format!("the index build memory must be {MIN_BUILD_MIB}..={MAX_BUILD_MIB} MiB")));
        }
        let model = self.embedding_model(model_id).await?.ok_or_else(|| query_err("unknown embedding model"))?;
        let name = index_name_for(&model.id);
        let ty = cast_type(&model);
        let ops = format!("{}_{}", model.storage.as_str(), model.metric.ops_suffix());
        let mut client = self.store.client().await?;
        require_vectors(&client).await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        role::assume(&tx, "cfa4_owner_mi").await?;
        // `build_mib` and `name` are checked; the statement cannot take parameters
        tx.batch_execute(&format!("SET LOCAL maintenance_work_mem = '{build_mib}MB'")).await.map_err(StoreError::postgres)?;
        let create = format!("CREATE INDEX IF NOT EXISTS {name} ON mi.embedding USING hnsw ((vec::{ty}) public.{ops}) WHERE model_id = '{}'", model.id);
        tx.batch_execute(&create).await.map_err(StoreError::postgres)?;
        let sql = format!("UPDATE mi.embedding_model SET index_name = $2, state = 'ready' WHERE id = $1::text::uuid RETURNING {MODEL_COLS}");
        let row = tx.query_one(&sql, &[&model_id, &name]).await.map_err(StoreError::postgres)?;
        let model = model_from(&row)?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(model)
    }

    /// The `limit` nearest segments of the active generations to `query`, for one model. A model
    /// that is not registered is an error, never an empty result.
    pub async fn search_embeddings(&self, model_id: &str, query: &[f32], limit: usize) -> Result<Vec<EmbeddingHit>, StoreError> {
        check_uuid("model id", model_id)?;
        if limit == 0 || limit > MAX_HITS {
            return Err(query_err(format!("limit must be 1..={MAX_HITS}")));
        }
        let model = self.embedding_model(model_id).await?.ok_or_else(|| query_err("unknown embedding model"))?;
        let literal = vector_literal(query, model.dims)?;
        let client = self.store.client().await?;
        require_vectors(&client).await?;
        let ty = cast_type(&model);
        let op = model.metric.operator();
        let limit = i64::try_from(limit).map_err(|_| query_err("limit is too large"))?;
        let sql = format!(
            "SELECT e.segment_id::text AS segment_id, (e.vec::{ty} {op} $2::text::{ty})::float8 AS distance \
             FROM mi.embedding e \
             JOIN mi.segment s ON s.id = e.segment_id \
             JOIN mi.index_generation g ON g.asset_id = s.asset_id AND g.generation = s.generation AND g.state = 'active' \
             WHERE e.model_id = $1::text::uuid \
             ORDER BY e.vec::{ty} {op} $2::text::{ty}, e.segment_id \
             LIMIT $3"
        );
        let rows = client.query(&sql, &[&model_id, &literal, &limit]).await.map_err(StoreError::postgres)?;
        rows.iter()
            .map(|row| {
                Ok(EmbeddingHit {
                    segment_id: row.try_get("segment_id").map_err(StoreError::postgres)?,
                    distance: row.try_get("distance").map_err(StoreError::postgres)?,
                })
            })
            .collect()
    }

    /// Delete every vector of a model and its index; the model row stays, `new` again. The
    /// user's "delete this model's index" (the vectors can be rebuilt, P9).
    pub async fn delete_model_embeddings(&self, model_id: &str) -> Result<u64, StoreError> {
        check_uuid("model id", model_id)?;
        let model = self.embedding_model(model_id).await?.ok_or_else(|| query_err("unknown embedding model"))?;
        let mut client = self.store.client().await?;
        require_vectors(&client).await?;
        let tx = client.transaction().await.map_err(StoreError::postgres)?;
        role::assume(&tx, "cfa4_owner_mi").await?;
        let name = index_name_for(&model.id);
        tx.batch_execute(&format!("DROP INDEX IF EXISTS mi.{name}")).await.map_err(StoreError::postgres)?;
        let removed = tx.execute("DELETE FROM mi.embedding WHERE model_id = $1::text::uuid", &[&model_id]).await.map_err(StoreError::postgres)?;
        tx.execute("UPDATE mi.embedding_model SET index_name = NULL, state = 'new' WHERE id = $1::text::uuid", &[&model_id])
            .await
            .map_err(StoreError::postgres)?;
        tx.commit().await.map_err(StoreError::postgres)?;
        Ok(removed)
    }
}

async fn vectors_present(client: &deadpool_postgres::Object) -> Result<bool, StoreError> {
    let row = client.query_one("SELECT to_regclass('mi.embedding') IS NOT NULL", &[]).await.map_err(StoreError::postgres)?;
    row.try_get(0).map_err(StoreError::postgres)
}

async fn require_vectors(client: &deadpool_postgres::Object) -> Result<(), StoreError> {
    if vectors_present(client).await? {
        Ok(())
    } else {
        Err(StoreError::VectorUnavailable { detail: "the pgvector extension is not enabled in the cfa4 database".into(), hint: VECTOR_HINT.into() })
    }
}
