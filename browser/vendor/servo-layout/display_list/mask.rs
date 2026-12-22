/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! meowrust: `mask-image` with a picture, as icons use it: the box shows where the picture is not transparent.
// shortcut: the first layer, with a picture that is not repeated over the box. Gradients, the other layers, `mask-clip`,
// `mask-mode` and a `<mask>` of the page (`url(#name)`) leave the box as it is, as before; add them when a page needs them.

use std::sync::Arc;

use app_units::Au;
use euclid::Size2D;
use style::computed_values::mask_origin::single_value::T as Origin;
use style::properties::ComputedValues;
use style::values::computed::Image;
use webrender_api::units::DeviceIntSize;
use webrender_api::{ClipChainId, FillRule, ImageMask, SpatialId};

use super::background::{get_cyclic, place};
use super::{BuilderForBoxFragment, DisplayListBuilder};
use crate::context::ResolvedImage;
use crate::display_list::stacking_context::StackingContext;
use crate::fragment_tree::BoxFragment;
use crate::replaced::NaturalSizes;

pub(crate) fn has_mask(style: &ComputedValues) -> bool {
    match style.get_svg().mask_image.0.first() {
        Some(Image::Url(url)) => url.url().is_some_and(|url| url.fragment().is_none()),
        Some(Image::ImageSet(_)) => true,
        _ => false,
    }
}

impl DisplayListBuilder<'_> {
    /// `clip`, and the mask of this box if it has one.
    pub(super) fn clip_with_mask(
        &mut self,
        fragment: &Arc<BoxFragment>,
        stacking_context: &StackingContext,
        spatial_id: SpatialId,
        clip: Option<ClipChainId>,
    ) -> Option<ClipChainId> {
        let with_style = fragment.with_style();
        let style = with_style.style();
        if !has_mask(&style) {
            return clip;
        }
        let svg = style.get_svg();
        let area = BuilderForBoxFragment::new(&with_style, stacking_context.containing_block_origin);
        let positioning_area = match get_cyclic(&svg.mask_origin.0, 0) {
            Origin::ContentBox => *area.content_rect(),
            Origin::PaddingBox => *area.padding_rect(),
            Origin::BorderBox => area.border_rect,
        };

        let node = fragment.base.tag.map(|tag| tag.node);
        let resolver = self.image_resolver.clone();
        let mask = match resolver.resolve_image(node, &svg.mask_image.0[0]) {
            Ok(ResolvedImage::Image { image, size, .. }) => {
                let placed = place(
                    get_cyclic(&svg.mask_size.0, 0),
                    get_cyclic(&svg.mask_repeat.0, 0),
                    (
                        get_cyclic(&svg.mask_position_x.0, 0),
                        get_cyclic(&svg.mask_position_y.0, 0),
                    ),
                    area.border_rect,
                    positioning_area,
                    NaturalSizes::from_width_and_height(size.width, size.height),
                );
                placed.and_then(|placed| {
                    // A far edge less a near one is not quite the size again: give it the smallest length of a layout.
                    let slack = Au(1).to_f32_px();
                    let covers = placed.tile_size.width + slack >= placed.bounds.width() &&
                        placed.tile_size.height + slack >= placed.bounds.height();
                    if placed.repeat && !covers {
                        return Some(None);
                    }
                    let scale = self.device_pixel_ratio.get();
                    let pixels: DeviceIntSize = Size2D::new(
                        placed.tile_size.width * scale,
                        placed.tile_size.height * scale,
                    )
                    .to_i32();
                    let image = resolver.image_key_from_cached_image(&image, pixels, node)?;
                    Some(Some(self.wr().define_clip_image_mask(
                        spatial_id,
                        ImageMask {
                            image,
                            rect: placed.bounds,
                        },
                        &[],
                        FillRule::Nonzero,
                    )))
                })
            },
            Ok(_) => Some(None),
            Err(_) => None,
        };
        let mask = match mask {
            Some(Some(mask)) => mask,
            Some(None) => return clip,
            // A picture that is not there, or not yet, hides the box: <https://drafts.fxtf.org/css-masking-1/#the-mask-image>.
            None => self.wr().define_clip_rect(spatial_id, Default::default()),
        };
        Some(self.wr().define_clip_chain(clip, [mask]))
    }
}
