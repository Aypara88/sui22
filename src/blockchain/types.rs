//! Type definitions for blockchain integration

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Sui object reference
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectRef {
    pub object_id: String,
    pub version: u64,
    pub digest: String,
}

/// Sui transaction digest
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionDigest(pub String);

/// Gas coin for transaction fees
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GasCoin {
    pub object_ref: ObjectRef,
    pub balance: u64,
}

/// Transaction effects
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionEffects {
    pub status: TransactionStatus,
    pub gas_used: GasUsed,
    pub created: Vec<ObjectRef>,
    pub mutated: Vec<ObjectRef>,
    pub deleted: Vec<ObjectRef>,
    pub events: Vec<SuiEvent>,
}

/// Transaction status
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status")]
pub enum TransactionStatus {
    Success,
    Failure { error: String },
}

/// Gas usage information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GasUsed {
    pub computation_cost: u64,
    pub storage_cost: u64,
    pub storage_rebate: u64,
}

/// Sui event
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuiEvent {
    pub id: EventId,
    pub package_id: String,
    pub transaction_module: String,
    pub sender: String,
    pub type_: String,
    pub parsed_json: Option<serde_json::Value>,
    pub bcs: Option<String>,
    pub timestamp_ms: Option<u64>,
}

/// Event ID
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventId {
    pub tx_digest: String,
    pub event_seq: u64,
}

/// Move function call
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MoveCall {
    pub package: String,
    pub module: String,
    pub function: String,
    pub type_arguments: Vec<String>,
    pub arguments: Vec<serde_json::Value>,
}

/// Transaction block
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionBlock {
    pub version: u32,
    pub sender: String,
    pub gas_data: GasData,
    pub expiration: Option<TransactionExpiration>,
    pub kind: TransactionKind,
}

/// Gas data for transaction
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GasData {
    pub payment: Vec<ObjectRef>,
    pub owner: String,
    pub price: u64,
    pub budget: u64,
}

/// Transaction expiration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum TransactionExpiration {
    None,
    Epoch { epoch: u64 },
}

/// Transaction kind
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum TransactionKind {
    ProgrammableTransaction {
        inputs: Vec<CallArg>,
        commands: Vec<Command>,
    },
}

/// Call argument
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum CallArg {
    Pure { bytes: Vec<u8> },
    Object { object_ref: ObjectRef },
}

/// Transaction command
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "command")]
pub enum Command {
    MoveCall {
        package: String,
        module: String,
        function: String,
        type_arguments: Vec<String>,
        arguments: Vec<Argument>,
    },
    TransferObjects {
        objects: Vec<Argument>,
        address: Argument,
    },
    SplitCoins {
        coin: Argument,
        amounts: Vec<Argument>,
    },
    MergeCoins {
        destination: Argument,
        sources: Vec<Argument>,
    },
}

/// Function argument
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Argument {
    GasCoin,
    Input { index: u16 },
    Result { index: u16 },
    NestedResult { index: u16, result_index: u16 },
}

/// Blockchain configuration for different networks
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkConfig {
    pub name: String,
    pub rpc_url: String,
    pub faucet_url: Option<String>,
    pub explorer_url: String,
}

impl NetworkConfig {
    pub fn devnet() -> Self {
        Self {
            name: "devnet".to_string(),
            rpc_url: "https://fullnode.devnet.sui.io:443".to_string(),
            faucet_url: Some("https://faucet.devnet.sui.io/gas".to_string()),
            explorer_url: "https://explorer.sui.io".to_string(),
        }
    }

    pub fn testnet() -> Self {
        Self {
            name: "testnet".to_string(),
            rpc_url: "https://fullnode.testnet.sui.io:443".to_string(),
            faucet_url: Some("https://faucet.testnet.sui.io/gas".to_string()),
            explorer_url: "https://explorer.sui.io".to_string(),
        }
    }

    pub fn mainnet() -> Self {
        Self {
            name: "mainnet".to_string(),
            rpc_url: "https://fullnode.mainnet.sui.io:443".to_string(),
            faucet_url: None,
            explorer_url: "https://explorer.sui.io".to_string(),
        }
    }
}
