// Maxwell's point-sampled rectangle may begin at the first pixel center.
// A same-size copy starts at the containing texel, not the next texel.
fn hopes_point_copy(s: [f32; 4], d: [i32; 4], src: &Surface, dst: &Surface) -> Option<vk::ImageCopy> {
    let w = d[2].checked_sub(d[0])?;
    let h = d[3].checked_sub(d[1])?;
    if w <= 0 || h <= 0 || d[0] < 0 || d[1] < 0 ||
        d[2] as u32 > dst.width || d[3] as u32 > dst.height ||
        s[0] < 0.0 || s[1] < 0.0 || s[2].floor() > src.width as f32 ||
        s[3].floor() > src.height as f32 ||
        s[2] - s[0] != w as f32 || s[3] - s[1] != h as f32 {
        return None;
    }
    let sub = vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR,
        mip_level: 0, base_array_layer: 0, layer_count: 1 };
    Some(vk::ImageCopy::default().src_subresource(sub).dst_subresource(sub)
        .src_offset(vk::Offset3D { x: s[0] as i32, y: s[1] as i32, z: 0 })
        .dst_offset(vk::Offset3D { x: d[0], y: d[1], z: 0 })
        .extent(vk::Extent3D { width: w as u32, height: h as u32, depth: 1 }))
}

#[cfg(test)]
#[test]
fn point_copy_preserves_the_first_texel_and_bounds() {
    let surface = Surface { va: 0, format: 0xd5, width: 1920, height: 1080,
        pitch: None, block_height_log2: 4 };
    let src = [0.5, 0.5, 1650.5, 928.5];
    let copy = hopes_point_copy(src, [0,0,1650,928], &surface, &surface).unwrap();
    assert_eq!((copy.src_offset.x, copy.src_offset.y), (0,0));
    assert_eq!((copy.extent.width, copy.extent.height), (1650,928));
    assert!(hopes_point_copy(src, [0,0,1920,1080], &surface, &surface).is_none());
    assert!(hopes_point_copy(src, [500,0,2150,928], &surface, &surface).is_none());
}
