#version 450
#extension GL_EXT_samplerless_texture_functions : require
layout(binding=0) uniform texture2D depthImage;
layout(push_constant) uniform Size { vec2 src; vec2 dst; } size;
float z(ivec2 p) {
    return texelFetch(depthImage, clamp(p,ivec2(0),ivec2(size.src)-1),0).r;
}
void main() {
    // Reconstruct depth on a continuous surface at the guest sample center.
    // At silhouettes keep the nearest sample to avoid a false depth halo.
    vec2 pos = gl_FragCoord.xy * size.src / size.dst - 0.5;
    ivec2 p = ivec2(floor(pos));
    vec2 f = fract(pos);
    float a = z(p), b = z(p+ivec2(1,0)), c = z(p+ivec2(0,1)), d = z(p+1);
    float lo = min(min(a,b), min(c,d)), hi = max(max(a,b),max(c,d));
    float limit = max(0.000002, min(hi, 1.0-lo) * 0.08);
    gl_FragDepth = hi-lo < limit ? mix(mix(a,b,f.x),mix(c,d,f.x),f.y)
                                 : z(ivec2(floor(pos+0.5)));
}
