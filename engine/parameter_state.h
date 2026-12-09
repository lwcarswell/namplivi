#pragma once
#include <array>
#include <cstdint>
#include "processing_node.h"

namespace namplivi {
// Entire frame is atomically snapshotted at a block boundary, not member-by-member.
struct ParameterFrame { uint64_t sequence=0;std::array<NodeParameters,32> nodes{}; };
}
