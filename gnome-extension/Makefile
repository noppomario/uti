# GNOME Shell Extension Makefile
UUID = uti@noppomario.github.io
INSTALL_DIR = $(HOME)/.local/share/gnome-shell/extensions/$(UUID)
SCHEMA_DIR = $(INSTALL_DIR)/schemas

.PHONY: install uninstall reinstall enable disable logs

install:
	@echo "Installing $(UUID)..."
	@mkdir -p $(INSTALL_DIR)
	@mkdir -p $(SCHEMA_DIR)
	@cp metadata.json $(INSTALL_DIR)/
	@cp extension.js $(INSTALL_DIR)/
	@cp schemas/*.xml $(SCHEMA_DIR)/
	@glib-compile-schemas $(SCHEMA_DIR)
	@echo "Installed to $(INSTALL_DIR)"
	@echo ""
	@echo "To enable the extension:"
	@echo "  make enable"
	@echo ""
	@echo "Or restart GNOME Shell (X11: Alt+F2, 'r', Enter)"
	@echo "On Wayland: Log out and log back in"

uninstall:
	@echo "Uninstalling $(UUID)..."
	@rm -rf $(INSTALL_DIR)
	@echo "Done"

reinstall: uninstall install

enable:
	@gnome-extensions enable $(UUID)
	@echo "Extension enabled"

disable:
	@gnome-extensions disable $(UUID)
	@echo "Extension disabled"

logs:
	@echo "Showing GNOME Shell logs (Ctrl+C to stop)..."
	@journalctl -f -o cat /usr/bin/gnome-shell | grep -i uti

# Development: watch for changes and reinstall
dev:
	@command -v inotifywait >/dev/null || { echo "inotifywait is missing: install inotify-tools"; exit 1; }
	@echo "Watching for changes..."
	@while true; do \
		inotifywait -q -e modify extension.js metadata.json || exit 1; \
		$(MAKE) reinstall || exit 1; \
		echo "Reinstalled. Restart GNOME Shell to apply changes."; \
	done
