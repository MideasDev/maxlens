// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// C interface of the MaxLens core. Strings and buffers belong to the document.
#ifndef MAXCORE_H
#define MAXCORE_H
#include <stddef.h>
#include <stdbool.h>
#include <stdint.h>
typedef struct MLDoc MLDoc;
MLDoc *ml_open(const uint8_t *data, size_t len, int32_t *error);
void ml_side(MLDoc *doc, size_t index, const uint8_t *data, size_t len);
int32_t ml_find_sides(MLDoc *doc, const uint8_t *path, size_t len);
int32_t ml_reload(MLDoc *doc, int32_t up);
void ml_close(MLDoc *doc);
const uint8_t *ml_json(const MLDoc *doc, size_t *len);
const float *ml_attr(const MLDoc *doc, size_t mesh, int32_t attribute, size_t *count);
const uint32_t *ml_index(const MLDoc *doc, size_t mesh, size_t group, size_t *count);
void ml_set_texture(MLDoc *doc, size_t index, const uint8_t *data, size_t len);
int32_t ml_find_textures(MLDoc *doc, const uint8_t *path, size_t len, const uint8_t *folders, size_t folders_len);
bool ml_has_texture(const MLDoc *doc, size_t index);
const uint8_t *ml_image(MLDoc *doc, size_t material, int32_t slot, size_t *len);
void ml_factor(const MLDoc *doc, size_t material, float *rgba);
int32_t ml_export(MLDoc *doc, const uint8_t *format, size_t format_len, const uint8_t *stem, size_t stem_len,
                  double metres_per_unit, double flat_metres_per_unit, int32_t up, uint32_t flags, const uint32_t *only, size_t only_count);
const uint8_t *ml_out_name(const MLDoc *doc, size_t index, size_t *len);
const uint8_t *ml_out_data(const MLDoc *doc, size_t index, size_t *len);
void ml_out_clear(MLDoc *doc);
#endif
