#!/bin/bash

set -e

echo "🚀 Installing Codex Session Daemon..."

# Build the daemon
echo "📦 Building daemon..."
cd "$(dirname "$0")"
cargo build --release

# Create binary directory
INSTALL_DIR="$HOME/.local/bin"
mkdir -p "$INSTALL_DIR"

# Copy binary
echo "📋 Installing binary to $INSTALL_DIR..."
cp target/release/codex-session-daemon "$INSTALL_DIR/"

# Make sure it's executable
chmod +x "$INSTALL_DIR/codex-session-daemon"

# Check if ~/.local/bin is in PATH
if [[ ":$PATH:" != *":$HOME/.local/bin:"* ]]; then
    echo "⚠️  Warning: $HOME/.local/bin is not in your PATH"
    echo "   Add this line to your ~/.bashrc or ~/.zshrc:"
    echo "   export PATH=\"\$HOME/.local/bin:\$PATH\""
fi

# Create Codex configuration
CODEX_CONFIG="$HOME/.codex/config.toml"
echo "⚙️  Configuring Codex integration..."

# Backup existing config if it exists
if [ -f "$CODEX_CONFIG" ]; then
    cp "$CODEX_CONFIG" "$CODEX_CONFIG.backup.$(date +%s)"
    echo "📋 Backed up existing config to $CODEX_CONFIG.backup.$(date +%s)"
fi

# Create .codex directory
mkdir -p "$HOME/.codex"

# Add our configuration
if ! grep -q "codex-session-daemon" "$CODEX_CONFIG" 2>/dev/null; then
    echo "" >> "$CODEX_CONFIG"
    echo "# Session management integration" >> "$CODEX_CONFIG"
    echo 'notify = ["codex-session-daemon", "event"]' >> "$CODEX_CONFIG"
    echo "" >> "$CODEX_CONFIG"
    echo "[mcp_servers.session_manager]" >> "$CODEX_CONFIG"
    echo 'command = "codex-session-daemon"' >> "$CODEX_CONFIG"
    echo 'args = ["mcp"]' >> "$CODEX_CONFIG"
    echo 'env = {}' >> "$CODEX_CONFIG"
    
    echo "✅ Added session management configuration to $CODEX_CONFIG"
else
    echo "✅ Session management already configured in $CODEX_CONFIG"
fi

echo ""
echo "🎉 Installation complete!"
echo ""
echo "📋 Available commands:"
echo "   codex-session-daemon list     - List sessions for current project"
echo "   codex-session-daemon show <id> - Show session details"
echo ""
echo "🔧 Testing installation..."
if codex-session-daemon --help > /dev/null 2>&1; then
    echo "✅ Daemon is working correctly"
else
    echo "❌ Installation may have issues. Check that $INSTALL_DIR is in your PATH"
fi

echo ""
echo "🚀 Now try using Codex in a project directory - sessions will be automatically saved!"
echo "   Use: codex-session-daemon list    (to see saved sessions)"
echo ""