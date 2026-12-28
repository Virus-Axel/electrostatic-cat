struct Params {
    time: f32,
    point_count: u32,
    width: u32,
    height: u32,
    camera_position: vec4<f32>,
    camera_right: vec4<f32>,
    camera_up: vec4<f32>,
    camera_forward: vec4<f32>,
}

struct PointOutput {
    position_and_color: vec4<f32>,
    blue_and_visible: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> output: array<PointOutput>;

const PI: f32 = 3.141592653589793;
const TAU: f32 = 6.283185307179586;

fn random_u32(state: ptr<function, u32>) -> u32 {
    var value = *state;
    value ^= value << 13u;
    value ^= value >> 17u;
    value ^= value << 5u;
    *state = value;
    return value;
}

fn random_float(state: ptr<function, u32>) -> f32 {
    return f32(random_u32(state)) / 4294967295.0;
}

fn transform_index(random: u32) -> u32 {
    let choice = random % 100u;
    if choice <= 33u {
        return 0u;
    }
    if choice <= 67u {
        return 1u;
    }
    if choice <= 85u {
        return 2u;
    }
    return 3u;
}

fn affine(index: u32, point: vec3<f32>) -> vec3<f32> {
    let p = vec4<f32>(point, 1.0);
    switch index {
        case 0u: {
            return vec3<f32>(
                dot(vec4<f32>(0.50, -0.20, 0.12, -0.52), p),
                dot(vec4<f32>(0.20, 0.50, 0.05, -0.15), p),
                dot(vec4<f32>(-0.08, 0.12, 0.48, -0.34), p)
            );
        }
        case 1u: {
            return vec3<f32>(
                dot(vec4<f32>(0.50, 0.20, -0.12, 0.52), p),
                dot(vec4<f32>(-0.20, 0.50, 0.05, -0.15), p),
                dot(vec4<f32>(0.08, 0.12, 0.48, 0.34), p)
            );
        }
        case 2u: {
            return vec3<f32>(
                dot(vec4<f32>(0.46, -0.08, 0.08, 0.0), p),
                dot(vec4<f32>(0.10, 0.45, -0.15, 0.50), p),
                dot(vec4<f32>(-0.12, 0.18, 0.42, 0.05), p)
            );
        }
        default: {
            return vec3<f32>(
                dot(vec4<f32>(0.40, 0.08, -0.10, 0.0), p),
                dot(vec4<f32>(-0.08, 0.40, 0.12, -0.48), p),
                dot(vec4<f32>(0.14, -0.10, 0.35, 0.0), p)
            );
        }
    }
}

fn base_variation(index: u32) -> u32 {
    switch index {
        case 0u: { return 0u; }
        case 1u: { return 1u; }
        case 2u: { return 2u; }
        default: { return 0u; }
    }
}

fn next_variation(index: u32) -> u32 {
    return (index + 1u) % 9u;
}

fn apply_variation(kind: u32, point: vec3<f32>, phase: f32, random: u32) -> vec3<f32> {
    let x = point.x;
    let y = point.y;
    let z = point.z;
    switch kind {
        case 0u: {
            let radius_squared = x * x + y * y;
            let twist = radius_squared * (1.0 + 0.22 * sin(phase));
            return vec3<f32>(
                x * sin(twist) - y * cos(twist),
                x * cos(twist) + y * sin(twist),
                z
            );
        }
        case 1u: {
            let inverse_radius = 1.0 / (x * x + y * y + z * z + 0.35 + 0.08 * cos(phase));
            return point * inverse_radius;
        }
        case 2u: {
            let frequency = 1.0 + 0.22 * cos(phase);
            return vec3<f32>(
                sin(x * frequency + 0.2 * sin(phase)),
                sin(y * frequency + 0.2 * cos(phase)),
                sin(z * frequency + 0.2 * sin(phase))
            );
        }
        case 3u: {
            let radius = max(sqrt(x * x + y * y), 0.0001);
            return vec3<f32>((x - y) * (x + y) / radius, 2.0 * x * y / radius, z);
        }
        case 4u: {
            return vec3<f32>(atan2(y, x) / PI, sqrt(x * x + y * y) - 1.0, z);
        }
        case 5u: {
            let radius = sqrt(x * x + y * y);
            let angle = atan2(y, x) / PI;
            let disc_angle = PI * radius;
            return vec3<f32>(angle * sin(disc_angle), angle * cos(disc_angle), z);
        }
        case 6u: {
            let radius = sqrt(x * x + y * y);
            let angle = atan2(y, x);
            return vec3<f32>(radius * sin(angle * radius), -radius * cos(angle * radius), z);
        }
        case 7u: {
            let frequency = 2.0 + 0.2 * sin(phase);
            return vec3<f32>(
                x + 0.24 * sin(frequency * y),
                y + 0.24 * sin(frequency * x),
                z + 0.18 * sin(frequency * (x - y))
            );
        }
        default: {
            let radius = sqrt(sqrt(x * x + y * y));
            var angle = 0.5 * atan2(y, x);
            if (random & 1u) == 0u {
                angle += PI;
            }
            return vec3<f32>(radius * cos(angle), radius * sin(angle), sign(z) * sqrt(abs(z)));
        }
    }
}

fn linear_weight(index: u32) -> f32 {
    switch index {
        case 0u: { return 0.72; }
        case 1u: { return 0.76; }
        case 2u: { return 0.66; }
        default: { return 0.62; }
    }
}

fn palette(index: u32) -> vec3<f32> {
    switch index {
        case 0u: { return vec3<f32>(0.10, 0.72, 1.00); }
        case 1u: { return vec3<f32>(1.00, 0.27, 0.18); }
        case 2u: { return vec3<f32>(0.44, 0.22, 1.00); }
        default: { return vec3<f32>(1.00, 0.76, 0.24); }
    }
}

fn project(point: vec3<f32>) -> PointOutput {
    let relative = point - params.camera_position.xyz;
    let depth = dot(relative, params.camera_forward.xyz);
    if depth <= 0.24 {
        return PointOutput(vec4<f32>(0.0), vec4<f32>(0.0));
    }
    let perspective = f32(params.width) * 0.46 / depth;
    let screen_x = f32(params.width) * 0.5 + dot(relative, params.camera_right.xyz) * perspective;
    let screen_y = f32(params.height) * 0.5 - dot(relative, params.camera_up.xyz) * perspective;
    return PointOutput(vec4<f32>(screen_x, screen_y, 0.0, 0.0), vec4<f32>(0.0, 1.0, 0.0, 0.0));
}

@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let id = invocation.x;
    if id >= params.point_count {
        return;
    }

    var random = id * 747796405u + 2891336453u;
    if random == 0u {
        random = 1u;
    }
    var point = vec3<f32>(
        (random_float(&random) - 0.5) * 0.8,
        (random_float(&random) - 0.5) * 0.8,
        (random_float(&random) - 0.5) * 0.8
    );
    var color = vec3<f32>(0.4, 0.6, 1.0);

    for (var iteration = 0u; iteration < 40u; iteration += 1u) {
        let random_value = random_u32(&random);
        let index = transform_index(random_value);
        let phase = params.time * (0.13 + f32(index) * 0.017) + f32(index) * 1.71;
        var q = affine(index, point);
        let scale = 1.0 + 0.09 * sin(phase * 0.73);
        let turn = 0.11 * sin(phase);
        let rotated_x = (q.x * cos(turn) - q.y * sin(turn)) * scale;
        let rotated_y = (q.x * sin(turn) + q.y * cos(turn)) * scale;
        q = vec3<f32>(
            rotated_x + 0.10 * sin(phase * 0.61),
            rotated_y + 0.10 * sin(phase * 0.53 + 1.0),
            q.z * (1.0 + 0.12 * cos(phase)) + 0.08 * sin(phase * 0.47)
        );

        let cycle = params.time / 24.0 + f32(index) * 0.71;
        let morph = 0.5 - 0.5 * cos(TAU * fract(cycle));
        let current = (base_variation(index) + u32(floor(cycle))) % 9u;
        let first_variation = apply_variation(current, q, phase, random_value);
        let second_variation = apply_variation(next_variation(current), q, phase + 0.8, random_value);
        let varied = mix(first_variation, second_variation, morph);
        let weight = clamp(linear_weight(index) + 0.08 * sin(phase * 0.41), 0.45, 0.85);
        point = mix(varied, q, weight);

        let palette_color = palette(index);
        let palette_wave = 0.82 + 0.18 * sin(params.time * 0.19 + vec3<f32>(0.0, 2.1, 4.2));
        color = mix(color, palette_color * palette_wave, 0.18);
    }

    let projected = project(point);
    output[id] = PointOutput(
        vec4<f32>(projected.position_and_color.xy, color.rg),
        vec4<f32>(color.b, projected.blue_and_visible.y, 0.0, 0.0)
    );
}
