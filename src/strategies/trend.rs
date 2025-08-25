use crate::utils::{wallet::Wallet, price_feed::get_price};
use crate::strategies::stop_loss::StopLoss;
use crate::utils::telegram::TelegramBot;
use solana_sdk::instruction::Instruction;
use ta::indicators::RelativeStrengthIndex;
use tokio::time::{sleep, Duration};
use reqwest::Client;
use std::sync::{Arc, Mutex};
use std::env;
use anyhow::Result;
use log::error;

#[derive(Clone)]
pub struct Trend {
    wallet: Wallet,
    telegram: TelegramBot,
    token_mint: String,
    period: usize,
    rsi_threshold: Arc<Mutex<f64>>,
    use_ai: Arc<Mutex<bool>>,
}

impl Trend {
    pub fn new(wallet: Wallet, telegram: TelegramBot, token_mint: String, period: usize) -> Self {
        Trend {
            wallet,
            telegram,
            token_mint,
            period,
            rsi_threshold: Arc::new(Mutex::new(30.0)),
            use_ai: Arc::new(Mutex::new(true)),
        }
    }

    pub async fn set_rsi_threshold(&self, threshold: f64) -> Result<()> {
        *self.rsi_threshold.lock().unwrap() = threshold;
        self.telegram.send_message(&format!("Set RSI threshold for {} to {}", self.token_mint, threshold)).await?;
        Ok(())
    }

    pub async fn set_use_ai(&self, use_ai: bool) -> Result<()> {
        *self.use_ai.lock().unwrap() = use_ai;
        self.telegram.send_message(&format!("Set AI usage for {} to {}", self.token_mint, use_ai)).await?;
        Ok(())
    }

    pub async fn start(&self) -> Result<()> {
        let mut prices = vec![];
        for _ in 0..self.period {
            prices.push(get_price(&self.token_mint, "SOL", &self.telegram).await?);
            sleep(Duration::from_secs(1)).await;
        }

        let use_ai = *self.use_ai.lock().unwrap();
        let rsi_threshold = *self.rsi_threshold.lock().unwrap();

        let should_buy = if use_ai {
            match get_ai_signal(&self.token_mint).await {
                Ok(signal) => signal == "buy",
                Err(e) => {
                    self.telegram.send_message(&format!("AI signal unavailable for {}: {}. Falling back to RSI.", self.token_mint, e)).await?;
                    let rsi_val = calculate_rsi(&prices, self.period)?;
                    rsi_val < rsi_threshold
                }
            }
        } else {
            let rsi_val = calculate_rsi(&prices, self.period)?;
            rsi_val < rsi_threshold
        };

        if should_buy {
            let current_price = get_price(&self.token_mint, "SOL", &self.telegram).await?;
            let instruction = Instruction {
                program_id: solana_sdk::pubkey::Pubkey::new_unique(), // Placeholder
                accounts: vec![],
                data: vec![],
            };
            self.wallet.send_transaction(instruction, &self.token_mint, "buy", current_price, 1000.0).await?;
            self.telegram.send_message(&format!(
                "Bought {} at {} (AI: {}, RSI Threshold: {})",
                self.token_mint, current_price, use_ai, rsi_threshold
            )).await?;

            // Post-buy monitoring for Trend is similar to Sniper.
            // This logic should be implemented with a select! loop
            // to monitor for profit-taking and stop-loss.
            // For now, removing the flawed detached stop-loss task.
        }
        Ok(())
    }
}

fn calculate_rsi(prices: &[f64], period: usize) -> Result<f64> {
    if prices.len() < period {
        return Err(anyhow::anyhow!("Not enough prices to calculate RSI"));
    }
    let mut rsi = RelativeStrengthIndex::new(period)?;
    for price in prices {
        rsi.next(*price);
    }
    Ok(rsi.next(prices.last().cloned().unwrap_or_default()))
}

async fn get_ai_signal(token_mint: &str) -> Result<String> {
    let client = Client::new();
    let api_key = env::var("GMGN_API_KEY")?;
    let url = format!("https://api.gmgn.ai/v1/signals/{}", token_mint);
    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", api_key))
        .send()
        .await?
        .json::<serde_json::Value>()
        .await?;
    let signal = response["signal"].as_str().unwrap_or("neutral").to_string();
    Ok(signal)
}