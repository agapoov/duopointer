CXX      ?= g++
TARGET   := duopointer.so
SRCS     := src/main.cpp src/gateway.cpp src/overlay.cpp
TEST_BIN := build/test_plugin
TEST_SRC := tests/test_plugin.cpp src/gateway.cpp src/overlay.cpp

CXXFLAGS_COMMON := -std=c++23 -Wall -Wextra -Wpedantic -O2 -Isrc
HYPRLAND_CFLAGS := $(shell pkg-config --cflags hyprland pixman-1 libdrm 2>/dev/null)
HYPRLAND_LIBS   := $(shell pkg-config --libs pixman-1 libdrm 2>/dev/null)

.PHONY: all clean test

all: $(TARGET)

$(TARGET): $(SRCS) src/gateway.hpp src/overlay.hpp
	@if ! pkg-config --exists hyprland; then \
		echo "Error: hyprland development headers not found via pkg-config." >&2; \
		echo "Install Hyprland headers (or run via hyprpm) to build $(TARGET)." >&2; \
		echo "You can still run standalone unit tests with: make test" >&2; \
		exit 1; \
	fi
	$(CXX) -shared -fPIC $(CXXFLAGS_COMMON) $(HYPRLAND_CFLAGS) $(SRCS) -o $(TARGET) $(HYPRLAND_LIBS)

test: $(TEST_BIN)
	./$(TEST_BIN)

$(TEST_BIN): $(TEST_SRC) src/gateway.hpp src/overlay.hpp
	@mkdir -p build
	$(CXX) $(CXXFLAGS_COMMON) -Werror $(TEST_SRC) -o $(TEST_BIN)

clean:
	rm -rf $(TARGET) build
