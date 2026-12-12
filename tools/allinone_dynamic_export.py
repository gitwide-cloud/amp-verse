"""Dynamic-padding candidate adapted from the pinned MIT ClubCraft model.

Copyright (c) 2026 The ClubCraft contributors. Original All-In-One architecture
copyright (c) 2023 Taejun Kim. Full MIT notice: allinone_frontend_check/LICENSE-CLUBCRAFT-MIT.
The reference module/classes stay unchanged; only fresh candidate instances differ.
"""


def pad_hidden(torch, hidden, window, two_d):
    shape = torch._shape_as_tensor(hidden)
    time_pad = (window - shape[2 if two_d else 1]).clamp(min=0)
    if two_d:
        stem_pad = (window - shape[1]).clamp(min=0)
        return torch.nn.functional.pad(hidden, (0, 0, 0, time_pad, 0, stem_pad))
    return torch.nn.functional.pad(hidden, (0, 0, 0, time_pad))


def create_model(torch, reference, config):
    """Replace candidate-only padding branches with runtime shape arithmetic."""
    class DynamicDinat(reference.Dinat):
        def forward(self, x):
            shortcut = x
            hidden = pad_hidden(torch, self.layernorm_before(x), self.window, self.two_d)
            outputs = []
            for attention in (self.attention, self.attention2):
                if attention is None:
                    continue
                value = attention(hidden)
                value = value[:, :x.shape[1], :x.shape[2]] if self.two_d else value[:, :x.shape[1]]
                outputs.append(shortcut + value)
            if self.double:
                features = torch.cat(outputs, dim=-1)
                shortcut = (outputs[0] + outputs[1]) / 2.
            else:
                features = outputs[0]
                shortcut = features
            return shortcut + self.output.dense(torch.nn.functional.gelu(
                self.intermediate.dense(self.layernorm_after(features))))

    class DynamicModel(reference.AllInOne):
        def __init__(self, cfg):
            super().__init__(cfg)
            for index, block in enumerate(self.encoder.layers):
                dilation = min(cfg["dilation_factor"] ** index, cfg["dilation_max"])
                common = (cfg["dim_embed"], cfg["num_heads"])
                tail = (cfg["mlp_ratio"], cfg["layer_norm_eps"])
                block.timelayer = DynamicDinat(*common, cfg["kernel_size"], dilation,
                                               cfg["double_attention"], False, *tail)
                block.instlayer = DynamicDinat(*common, 5, 1, False, True, *tail)

    return DynamicModel(config)
