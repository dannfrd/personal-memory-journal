// ==============================================================================
// PM2 Ecosystem Config for Full-Rust Lovelog Server (Single Binary, ~20 MB RAM)
// Replaces both lovelog-web (900M) and lovelog-api (450M)
// ==============================================================================
module.exports = {
  apps: [
    {
      name: "lovelog-rust",
      script: "./target/release/lovelog",
      cwd: "/var/www/personal-memory-journal",
      interpreter: "none",
      instances: 1,
      exec_mode: "fork",
      max_memory_restart: "200M",
      env: {
        RUST_ENV: "production",
        RUST_LOG: "lovelog=info",
        HOST: "127.0.0.1",
        PORT: "3000",
        DB_POOL_SIZE: "10",
        API_CACHE_TTL_MS: "30000",
        UPLOAD_DIR: process.env.UPLOAD_DIR || "/var/www/lovelog-uploads",
      },
    },
  ],
};
