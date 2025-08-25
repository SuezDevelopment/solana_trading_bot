use crate::utils::{ wallet::Wallet, price_feed::get_price };
use crate::strategies::stop_loss::StopLoss;
use crate::utils::telegram::TelegramBot;
use solana_sdk::instruction::Instruction;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tokio::time::{ sleep, Duration };
use anyhow::Result;
use log::{error, info};

#[derive(Clone)]
pub struct Sniper {
    wallet: Wallet,
    telegram: TelegramBot,
    profit_target: Arc<Mutex<f64>>, // e.g., 0.1 for 10%
}

impl Sniper {
    pub fn new(wallet: Wallet, telegram: TelegramBot) -> Self {
        Sniper {
            wallet,
            telegram,
            profit_target: Arc::new(Mutex::new(0.1)),
        }
    }

    pub async fn set_profit_target(&self, target: f64) -> Result<()> {
        *self.profit_target.lock().unwrap() = target;
        self.telegram.send_message(&format!("Set sniper profit target to {}%", target * 100.0)).await?;
        Ok(())
    }

    pub async fn start(
        &self,
        token_mint: String,
        mut pool_rx: broadcast::Receiver<String>
    ) -> Result<()> {
        info!("Sniper started for token: {}", token_mint);
        loop {
            match pool_rx.recv().await {
                Ok(pool_id) => {
                    if pool_id == token_mint {
                        info!("Sniping token {}", token_mint);
                        let entry_price = get_price(&token_mint, "SOL", &self.telegram).await?;
                        let instruction = Instruction {
                            program_id: solana_sdk::pubkey::Pubkey::new_unique(), // Placeholder
                            accounts: vec![],
                            data: vec![],
                        };
                        self.wallet.send_transaction(instruction, &token_mint, "buy", entry_price, 1000.0).await?;
                        self.telegram.send_message(&format!("Sniped {} at {}", token_mint, entry_price)).await?;

                        // --- Post-Snipe Monitoring Logic ---
                        let mut stop_loss = StopLoss::new(entry_price, 0.05, 0.05);
                        let mut interval = tokio::time::interval(Duration::from_secs(5));

                        loop {
                            tokio::select! {
                                _ = interval.tick() => {
                                    let current_price = match get_price(&token_mint, "SOL", &self.telegram).await {
                                        Ok(p) => p,
                                        Err(e) => {
                                            error!("Failed to get price for {}: {}", token_mint, e);
                                            continue;
                                        }
                                    };

                                    // Check for profit
                                    let profit_target = *self.profit_target.lock().unwrap();
                                    let profit_price = entry_price * (1.0 + profit_target);
                                    if current_price >= profit_price {
                                        info!("Profit target hit for {}. Selling at {}", token_mint, current_price);
                                        self.sell(&token_mint, current_price).await?;
                                        return Ok(());
                                    }

                                    // Check for stop-loss
                                    if stop_loss.check(current_price) {
                                        info!("Stop-loss triggered for {}. Selling at {}", token_mint, current_price);
                                        self.sell(&token_mint, current_price).await?;
                                        return Ok(());
                                    }
                                }
                            }
                        }
                    }
                }
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    error!("Sniper for {} lagged behind {} messages.", token_mint, n);
                    continue;
                }
                Err(e) => {
                    error!("Sniper for {} received an error: {}", token_mint, e);
                    return Err(e.into());
                }
            }
        }
    }

    async fn sell(&self, token_mint: &str, price: f64) -> Result<()> {
        let instruction = Instruction {
            program_id: solana_sdk::pubkey::Pubkey::new_unique(), // Placeholder
            accounts: vec![],
            data: vec![],
        };
        self.wallet.send_transaction(instruction, token_mint, "sell", price, 1000.0).await?;
        self.telegram.send_message(&format!("Sold {} at profit target: {}", token_mint, price)).await?;
        Ok(())
    }
}
