// Developer-only bindings to the complete, unmodified pinned MIT NATTEN kernels.
#include <torch/extension.h>
namespace natten {
torch::Tensor natten1dqkrpb_cpu_forward(const torch::Tensor&, const torch::Tensor&, const torch::Tensor&, const int);
torch::Tensor natten1dav_cpu_forward(const torch::Tensor&, const torch::Tensor&, const int);
torch::Tensor natten2dqkrpb_cpu_forward(const torch::Tensor&, const torch::Tensor&, const torch::Tensor&, const int);
torch::Tensor natten2dav_cpu_forward(const torch::Tensor&, const torch::Tensor&, const int);
}
PYBIND11_MODULE(TORCH_EXTENSION_NAME, m) {
    m.def("qk1", &natten::natten1dqkrpb_cpu_forward);
    m.def("av1", &natten::natten1dav_cpu_forward);
    m.def("qk2", &natten::natten2dqkrpb_cpu_forward);
    m.def("av2", &natten::natten2dav_cpu_forward);
}
