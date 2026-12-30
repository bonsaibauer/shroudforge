// SPDX-License-Identifier: MIT
// The creator's stage: the misty backdrop, three lights (a warm key low from the camera's side, a strong violet light
// from behind and above, a cool rim), a sky light and the environment's reflections, and a soft floor shadow (study 4.3:
// the game's tiles show these; the spike's neutral studio made the skin pale). Every number the look depends on is in
// LOOK, so it is tuned in one place.
import * as THREE from 'three';

/** The stage's tuning. Colours are sRGB hex; positions are in the view's space (the character at the origin facing +z,
 *  the creator's cameras in front of it towards -x). */
// Lane 2's first pass (12-19) searched the key, rim, ambient and exposure against presets 1, 2 and 5. Lane 6 (12-19)
// then fitted the lights against all 25 creator presets at once. Each light was drawn alone into a linear picture, so
// any mix could be scored without the GPU. The fit used the fidelity test's scores (cell colour delta E and SSIM, mean
// and worst tile), kept every tile better than before, and held the cells' brightness spread and chroma to the game's,
// so a flat, grey picture could not win by averaging the shading out. Over the 25 tiles: colour 16.94 -> 15.28 (worst
// 20.47 -> 18.67), SSIM 0.404 -> 0.418 (worst 0.304 -> 0.316); out/char3d-fidelity has the run. The single colours look
// odd (a red sky light, a green top in the environment). Only their sum is fitted, the game's purple shadows with warm
// lit skin, so change them together or not at all. The game's tiles come from two lighting setups (presets 1-15 lit
// purple, 16-25 warmer), and one look sits between them.
// AgX stays: at the same stage of the search the Neutral curve was worse on all four scores (lane 6); ACES was too
// contrasty (lane 2).
export const LOOK = Object.freeze({
  exposure: 1.5,
  toneMapping: 'agx',
  // the key: warm peach, low from the camera's side
  key: { color: '#ffbc97', intensity: 1.458, position: [-2.7762, 0.5209, 1.0105] },
  // a cool rim from behind, to part the hair and shoulders from the backdrop
  rim: { color: '#d2e8ff', intensity: 1.926, position: [-0.7255, 2.1213, -1.9934] },
  // the violet light from behind and above that gives the tiles their purple edges and shadows (none: intensity 0)
  back: { color: '#8974ff', intensity: 4.732, position: [-1.625, 2.1213, -1.3636] },
  // the sky/ground light and the environment's reflections
  ambient: { sky: '#ff1f03', ground: '#020401', intensity: 0.753 },
  env: { top: '#2aa21f', horizon: '#ffccf1', bottom: '#010402', intensity: 0.435 },
  // the backdrop: the tiles' dark navy (top and bottom fitted to six tiles' backdrop pixels, mean error 9.7 of 255: their
  // misty wisps average out), a faint mist behind the shoulders for depth
  backdrop: { top: '#121129', bottom: '#070c18', mist: '#3a4a8a', mistStrength: 0.08, mistCentre: [0.5, 0.7], mistRadius: 0.45 },
  floor: { radius: 0.55, opacity: 0.45 },
  // the eyes' wet layer over the iris (no cornea mesh in the art)
  cornea: { strength: 0.8, roughness: 0.04 },
});

const lin = (hex) => new THREE.Color(hex);  // three converts sRGB hex to its linear working space

/** The backdrop: one full-screen triangle pair at the far plane, drawn first (cheap: no texture, a few ALU ops). */
function backdrop(look) {
  const b = look.backdrop;
  const mat = new THREE.ShaderMaterial({
    uniforms: {
      top: { value: lin(b.top) }, bottom: { value: lin(b.bottom) }, mist: { value: lin(b.mist) },
      mistStrength: { value: b.mistStrength }, centre: { value: new THREE.Vector2(...b.mistCentre) }, radius: { value: b.mistRadius },
      aspect: { value: 1 },
    },
    vertexShader: 'varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4( position.xy, 1.0, 1.0 ); }',
    fragmentShader: `
uniform vec3 top, bottom, mist; uniform float mistStrength, radius, aspect; uniform vec2 centre; varying vec2 vUv;
void main() {
	vec3 c = mix( bottom, top, smoothstep( 0.0, 1.0, vUv.y ) );
	vec2 d = ( vUv - centre ) * vec2( aspect, 1.0 );
	c += mist * mistStrength * exp( - dot( d, d ) / ( radius * radius ) );
	gl_FragColor = vec4( c, 1.0 );
	#include <colorspace_fragment>
}`,
    depthTest: false, depthWrite: false,
  });
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), mat);
  mesh.frustumCulled = false;
  mesh.renderOrder = -1000;
  mesh.name = 'backdrop';
  return mesh;
}

/** A soft round shadow under the feet. */
function floor(look) {
  const mat = new THREE.ShaderMaterial({
    uniforms: { opacity: { value: look.floor.opacity } },
    vertexShader: 'varying vec2 vUv; void main() { vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 ); }',
    fragmentShader: 'uniform float opacity; varying vec2 vUv; void main() { float r = length( vUv - 0.5 ) * 2.0; gl_FragColor = vec4( 0.0, 0.0, 0.0, opacity * ( 1.0 - smoothstep( 0.2, 1.0, r ) ) ); }',
    transparent: true, depthWrite: false,
  });
  const mesh = new THREE.Mesh(new THREE.PlaneGeometry(look.floor.radius * 2, look.floor.radius * 2), mat);
  mesh.rotation.x = -Math.PI / 2;
  mesh.position.y = 0.002;
  mesh.renderOrder = -1;
  mesh.name = 'floor';
  return mesh;
}

/** A small gradient room for the environment's reflections and soft light (made once per view, then only its texture). */
function environment(renderer, look) {
  const e = look.env;
  const room = new THREE.Scene();
  const geo = new THREE.SphereGeometry(5, 24, 12);
  const mat = new THREE.ShaderMaterial({
    side: THREE.BackSide,
    uniforms: { top: { value: lin(e.top) }, horizon: { value: lin(e.horizon) }, bottom: { value: lin(e.bottom) } },
    vertexShader: 'varying vec3 vDir; void main() { vDir = normalize( position ); gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 ); }',
    fragmentShader: 'uniform vec3 top, horizon, bottom; varying vec3 vDir; void main() { float y = normalize( vDir ).y; vec3 c = y > 0.0 ? mix( horizon, top, pow( y, 0.6 ) ) : mix( horizon, bottom, pow( -y, 0.5 ) ); gl_FragColor = vec4( c, 1.0 ); }',
  });
  room.add(new THREE.Mesh(geo, mat));
  const pmrem = new THREE.PMREMGenerator(renderer);
  const target = pmrem.fromScene(room, 0.02);
  pmrem.dispose();
  geo.dispose();
  mat.dispose();
  return target;
}

/** Builds the stage into `scene`. Returns {update(aspect), dispose()}. */
export function buildStage(renderer, scene, look = LOOK) {
  renderer.toneMapping = look.toneMapping === 'aces' ? THREE.ACESFilmicToneMapping : look.toneMapping === 'agx' ? THREE.AgXToneMapping
    : look.toneMapping === 'neutral' ? THREE.NeutralToneMapping : THREE.NoToneMapping;
  renderer.toneMappingExposure = look.exposure;
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  const made = [];
  const add = (o) => { scene.add(o); made.push(o); return o; };
  const bg = add(backdrop(look));
  add(floor(look));
  const key = add(new THREE.DirectionalLight(lin(look.key.color), look.key.intensity));
  key.position.set(...look.key.position);
  key.name = 'key';
  const rim = add(new THREE.DirectionalLight(lin(look.rim.color), look.rim.intensity));
  rim.position.set(...look.rim.position);
  rim.name = 'rim';
  // the third light only when the look has one (each light is a little more work for every pixel of the character)
  if (look.back?.intensity > 0) {
    const back = add(new THREE.DirectionalLight(lin(look.back.color), look.back.intensity));
    back.position.set(...look.back.position);
    back.name = 'back';
  }
  add(new THREE.HemisphereLight(lin(look.ambient.sky), lin(look.ambient.ground), look.ambient.intensity)).name = 'ambient';
  let env = null;
  if (look.env.intensity > 0) {
    env = environment(renderer, look);
    scene.environment = env.texture;
    scene.environmentIntensity = look.env.intensity;
  }
  return {
    update(aspect) { bg.material.uniforms.aspect.value = aspect; },
    dispose() {
      for (const o of made) {
        scene.remove(o);
        o.geometry?.dispose();
        o.material?.dispose();
        o.dispose?.();
      }
      if (env) { scene.environment = null; env.dispose(); }
    },
  };
}
