// The menu of settings over the game's picture: drawn on the CPU into texels, in the system's
// font, as the panel is (metal4_panel.h). Knows nothing of what its rows mean.
//
// The text: lines parted by '\n'. The first is the title, the last the keys. A line between that
// begins with '#' is a heading; every other is a row, its name and its value parted by '\t'.
// `selected` counts the rows alone, from 0.
#pragma once
#import <Foundation/Foundation.h>
#import "metal4_panel.h"

SeamsPanelSize graphics_layer_metal4_menu_size(NSString *text, double scale);
// `texels` holds width x height of BGRA of 8 bits, colours multiplied by alpha.
void graphics_layer_metal4_draw_menu(uint8_t *texels, SeamsPanelSize size, NSString *text, uint32_t selected, double scale);
