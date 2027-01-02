package main

import (
	"os"
	"path/filepath"
	"runtime"
	"strings"

	"github.com/egoist/mygo/ui"
)

// appConfigDir follows the platform's standard user configuration directory,
// matching Qcin TUI's dirs::config_dir(): ~/.config on Linux, ~/Library/
// Application Support on macOS and %AppData% on Windows (honouring
// XDG_CONFIG_HOME on Unix).
func appConfigDir() string {
	if dir, err := os.UserConfigDir(); err == nil && dir != "" {
		return filepath.Join(dir, "qcin")
	}
	if home, err := os.UserHomeDir(); err == nil && home != "" {
		return filepath.Join(home, ".config", "qcin")
	}
	return ""
}

func legacyConfigDir() string {
	if home, err := os.UserHomeDir(); err == nil && home != "" {
		return filepath.Join(home, ".config", "qcin")
	}
	return ""
}

// bindAppShortcut registers Alt+* everywhere so Ctrl/Esc/Tab reach the CLI,
// and adds Command+* on macOS for familiar native shortcuts.
func bindAppShortcut(key ui.Key, fn func()) {
	ui.Shortcut(ui.Alt, key, fn)
	if runtime.GOOS == "darwin" {
		ui.Shortcut(ui.Super, key, fn)
	}
}

func appMenuAccelerator(acc string) string {
	if runtime.GOOS == "darwin" && strings.HasPrefix(acc, "Alt+") {
		return "Cmd+" + strings.TrimPrefix(acc, "Alt+")
	}
	return acc
}

func samePathPrefix(path, prefix string) bool {
	if runtime.GOOS == "windows" {
		return len(path) >= len(prefix) && strings.EqualFold(path[:len(prefix)], prefix)
	}
	return strings.HasPrefix(path, prefix)
}
