// A radar made of cells. The uniforms are described in docs/themes.md.
void main() {
  vec2 at = vec2(gl_FragCoord.x, size.y - gl_FragCoord.y);
  vec2 p = (at - center) / radius;
  float cell = 13.0;
  vec2 grid = (floor(p * cell) + 0.5) / cell;
  vec2 inside = fract(p * cell) - 0.5;
  float far = length(grid);

  // One turn takes seven seconds whatever the agent does. The edge in front is
  // soft, so the cells light up one after another without a jerk.
  float beam = fract(atan(grid.y, grid.x) / 6.28318 - time / 7.0);
  float glow = pow(beam, 4.0) * smoothstep(1.0, 0.975, beam) + 0.16;
  glow *= step(far, 1.0) * step(max(abs(inside.x), abs(inside.y)), 0.38);

  float ring = exp(-pow((length(p) - 1.09) * 60.0, 2.0));
  vec3 c = mix(violet, pearl, glow * glow * 0.5) * (glow + ring * 0.6) * opening;
  color = vec4(c, clamp(max(c.g, max(c.r, c.b)), 0.0, 1.0));
}
