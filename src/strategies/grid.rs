use crate::utils::{wallet::Wallet, price_feed::get_price};
use crate::strategies::stop_loss::StopLoss;
use crate::utils::telegram::TelegramBot;
use solana_sdk::instruction::Instruction;
use std::sync::{Arc, Mutex};
use tokio::time::{sleep, Duration};
use anyhow::Result;
use log::error;

#[derive(Clone)]
pub struct Grid {
    wallet: Wallet,
    telegram: TelegramBot,
    token_mint: String,
    grid_levels: Arc<Mutex<Vec<f64>>>,
    amount_per_order: f64,
}

impl Grid {
    pub fn new(wallet: Wallet, telegram: TelegramBot, token_mint: String, grid_levels: Vec<f64>, amount_per_order: f64) -> Self {
        Grid {
            wallet,
            telegram,
            token_mint,
            grid_levels: Arc::new(Mutex::new(grid_levels)),
            amount_per_order,
        }
    }

    pub async fn set_grid_levels(&self, levels: Vec<f64>) -> Result<()> {
        *self.grid_levels.lock().unwrap() = levels;
        let message = format!("Set grid levels for {}: {:?}", self.token_mint, self.grid_levels.lock().unwrap());
        self.telegram.send_message(&message).await?;
        Ok(())
    }

    pub async fn start(&self) -> Result<()> {
        let current_price = get_price(&self.token_mint, "SOL", &self.telegram).await?;
        let grid_levels = self.grid_levels.lock().unwrap().clone();

        for &level in &grid_levels {
            if current_price <= level {
                let instruction = Instruction {
                    program_id: solana_sdk::pubkey::Pubkey::new_unique(), // Placeholder
                    accounts: vec![],
                    data: vec![],
                };
                self.wallet.send_transaction(instruction, &self.token_mint, "buy", level, self.amount_per_order).await?;
                self.telegram.send_message(&format!("Placed buy order for {} at {}", self.token_mint, level)).await?;
            } else {
                let instruction = Instruction {
                    program_id: solana_sdk::pubkey::Pubkey::new_unique(), // Placeholder
                    accounts: vec![],
                    data: vec![],
                };
                self.wallet.send_transaction(instruction, &self.token_mint, "sell", level, self.amount_per_order).await?;
                self.telegram.send_message(&format!("Placed sell order for {} at {}", self.token_mint, level)).await?;
            }
        }

        // The logic for grid stop-loss is more complex and would require
        // managing the stop-loss for each grid level or an aggregate position.
        // For now, the detached stop-loss task is removed as part of the refactor.
        // A proper implementation would need a more sophisticated state management.
        Ok(())
    }
}