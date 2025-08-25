mod utils;
mod strategies;

use anyhow::Result;
use strategies::{sniper::Sniper, grid::Grid, trend::Trend};
use utils::{wallet::Wallet, telegram::{TelegramBot, BotCommand}, trade_log::TradeLog, price_feed};
use tokio::sync::{mpsc, broadcast};
use std::collections::HashMap;
use log::error;
use anyhow::Result;
use tokio::task::JoinHandle;

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::init();
    let telegram = TelegramBot::new();
    let trade_log = TradeLog::new()?;
    let wallet = Wallet::new(telegram.clone(), trade_log.clone());
    let tokens = vec![
        "A3eME5Ceth4uKS29V4a3eS7Znx2H99v3Hkw3M49eN7jR".to_string(), // PENG
        "DezXAZ8z7PnrnRJjz3wXBoRgixCa6xjnB7YaB1pPB263".to_string(), // BONK
        "EKpQGSJtjMFqKZ9u4uhkkR3eFfrk7unuZHKtvsH7BVvb".to_string(), // WIF
        "So11111111111111111111111111111111111111112".to_string(), // SOL
    ];

    let (_tx, mut rx) = mpsc::channel::<BotCommand>(100);
    let (pool_tx, _) = broadcast::channel::<String>(100);
    let mut strategies: HashMap<String, (Sniper, Grid, Trend)> = HashMap::new();
    let mut active_tasks: HashMap<String, Vec<JoinHandle<()>>> = HashMap::new();

    for token in &tokens {
        strategies.insert(
            token.clone(),
            (
                Sniper::new(wallet.clone(), telegram.clone()),
                Grid::new(
                    wallet.clone(),
                    telegram.clone(),
                    token.clone(),
                    vec![0.000018, 0.000019, 0.00002, 0.000021],
                    1000.0,
                ),
                Trend::new(wallet.clone(), telegram.clone(), token.clone(), 14),
            ),
        );
    }

    let price_feed_telegram = telegram.clone();
    let price_feed_pool_tx = pool_tx.clone();
    tokio::spawn(async move {
        if let Err(e) = price_feed::monitor_new_pools(&price_feed_telegram, price_feed_pool_tx).await {
            error!("Price feed monitoring task failed: {}", e);
        }
    });

    // Handle commands
    while let Some(command) = rx.recv().await {
        let res = handle_command(
            command,
            &tokens,
            &mut active_tasks,
            &mut strategies,
            &wallet,
            &telegram,
            &trade_log,
            &pool_tx,
        )
        .await;

        if let Err(e) = res {
            error!("Error handling command: {}", e);
            if let Err(e2) = telegram.send_message(&format!("Error: {}", e)).await {
                error!("Failed to send error message to Telegram: {}", e2);
            }
        }
    }
    Ok(())
}

async fn handle_command(
    command: BotCommand,
    tokens: &[String],
    active_tasks: &mut HashMap<String, Vec<JoinHandle<()>>>,
    strategies: &mut HashMap<String, (Sniper, Grid, Trend)>,
    wallet: &Wallet,
    telegram: &TelegramBot,
    trade_log: &TradeLog,
    pool_tx: &broadcast::Sender<String>,
) -> Result<()> {
    match command {
        BotCommand::Start(token) => {
            if tokens.contains(&token) && !active_tasks.contains_key(&token) {
                if let Some((sniper, grid, trend)) = strategies.get(&token) {
                    let mut handles = Vec::new();

                    let pool_rx = pool_tx.subscribe();
                    let sniper_handle = tokio::spawn({
                        let token = token.clone();
                        let sniper = sniper.clone();
                        async move {
                            if let Err(e) = sniper.start(token, pool_rx).await {
                                error!("Sniper strategy for {} failed: {}", token, e);
                            }
                        }
                    });
                    handles.push(sniper_handle);

                    let grid_handle = tokio::spawn({
                        let grid = grid.clone();
                        async move {
                            if let Err(e) = grid.start().await {
                                error!("Grid strategy failed: {}", e);
                            }
                        }
                    });
                    handles.push(grid_handle);

                    let trend_handle = tokio::spawn({
                        let trend = trend.clone();
                        async move {
                            if let Err(e) = trend.start().await {
                                error!("Trend strategy failed: {}", e);
                            }
                        }
                    });
                    handles.push(trend_handle);

                    active_tasks.insert(token.clone(), handles);
                    telegram.send_message(&format!("Started strategies for {}", token)).await?;
                }
            }
        }
        BotCommand::Stop(token) => {
            if let Some(handles) = active_tasks.remove(&token) {
                for handle in handles {
                    handle.abort();
                }
                telegram.send_message(&format!("Stopped strategies for {}", token)).await?;
            } else {
                telegram.send_message(&format!("No active strategies for {}", token)).await?;
            }
        }
        BotCommand::Balance(token) => {
            wallet.get_balance(&token).await?;
        }
        BotCommand::Status => {
            let active_tokens: Vec<_> = active_tasks.keys().collect();
            let status = if active_tokens.is_empty() {
                "No active strategies.".to_string()
            } else {
                format!("Active strategies for tokens: {:?}", active_tokens)
            };
            telegram.send_message(&status).await?;
        }
        BotCommand::SetParams(token, strategy, key, value) => {
            if let Some((sniper, grid, trend)) = strategies.get(&token) {
                match strategy.as_str() {
                    "sniper" => {
                        if key == "profit_target" {
                            match value.parse::<f64>() {
                                Ok(target) => sniper.set_profit_target(target).await?,
                                Err(_) => {
                                    telegram.send_message("Invalid profit target. Please provide a number.").await?;
                                }
                            }
                        }
                    }
                    "grid" => {
                        if key == "grid_levels" {
                            let levels: Vec<f64> = value
                                .split(',')
                                .filter_map(|v| v.trim().parse::<f64>().ok())
                                .collect();

                            if levels.is_empty() {
                                telegram.send_message("Invalid grid levels. Please provide a comma-separated list of numbers.").await?;
                            } else {
                                grid.set_grid_levels(levels).await?;
                            }
                        }
                    }
                    "trend" => {
                        if key == "rsi_threshold" {
                           match value.parse::<f64>() {
                                Ok(threshold) => trend.set_rsi_threshold(threshold).await?,
                                Err(_) => {
                                    telegram.send_message("Invalid RSI threshold. Please provide a number.").await?;
                                }
                            }
                        } else if key == "use_ai" {
                            match value.parse::<bool>() {
                                Ok(use_ai) => trend.set_use_ai(use_ai).await?,
                                Err(_) => {
                                    telegram.send_message("Invalid value for use_ai. Please provide 'true' or 'false'.").await?;
                                }
                            }
                        }
                    }
                    _ => {
                        telegram.send_message("Invalid strategy").await?;
                    }
                }
            }
        }
        BotCommand::Profit(token) => {
            let current_price = price_feed::get_price(&token, "SOL", telegram).await?;
            let (profit, percentage) = trade_log.calculate_profit(&token, current_price)?;
            telegram
                .send_message(&format!(
                    "Profit for {}: ${:.2} ({:.2}%)",
                    token, profit, percentage
                ))
                .await?;
        }
    }

    Ok(())
}