BUILD_DIR ?= ../build/tools
CFLAGS    = -O3 -g -Wall -I../FreeRTOS-Trace
LDFLAGS   =

SRC     = gentrace.c
OBJECTS = $(BUILD_DIR)/gentrace.o
EXE     = $(BUILD_DIR)/gentrace

.PHONY: all clean distclean test test-irq-latency

all: $(EXE)

test: $(EXE)
	GENTRACE=$(abspath $(EXE)) python3 -m unittest discover -s . -p 'test_*.py' -v

test-irq-latency: $(EXE)
	python3 -m unittest discover -s . -p 'test_irq_latency.py' -v

$(EXE): $(OBJECTS)
	mkdir -p $(BUILD_DIR)
	$(CC) $(CFLAGS) $(LDFLAGS) -o $@ $^

$(OBJECTS): ../FreeRTOS-Trace/btf_trace.h

$(BUILD_DIR)/%.o: %.c
	mkdir -p $(BUILD_DIR)
	$(CC) -c -o $@ $< $(CFLAGS)

clean:
	-$(RM) $(OBJECTS) $(EXE)

distclean: clean

