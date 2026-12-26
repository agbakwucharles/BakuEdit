/** Draws the stickers and writes presets/stickers.json. All of them are original and belong to this project. */
import { writeFileSync } from "node:fs";

const INK = "#1b1b1f";
const line = (w = 10) => `stroke="${INK}" stroke-width="${w}" stroke-linejoin="round" stroke-linecap="round"`;
const list = [];
/** The white edge comes from the same shapes, drawn wider below. */
const add = (id, name, tags, body, edge = true) => {
  const under = edge ? `<g fill="#fff" stroke="#fff" stroke-width="34" stroke-linejoin="round" stroke-linecap="round">${body.replace(/ (fill|stroke|stroke-width|opacity)="[^"]*"/g, "").replace(/<g data-in[\s\S]*?<\/g>/g, "")}</g>` : "";
  list.push({ id, name, tags, svg: `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">${under}${body}</svg>` });
};
const face = (inner, fill = "#ffd23f") => `<circle cx="256" cy="256" r="190" fill="${fill}" ${line()}/><g data-in="1">${inner}</g>`;
const eyes = `<ellipse cx="190" cy="220" rx="20" ry="30" fill="${INK}"/><ellipse cx="322" cy="220" rx="20" ry="30" fill="${INK}"/>`;
const star = (cx, cy, r, k = 0.45, n = 5) => Array.from({ length: n * 2 }, (_, i) => { const a = -Math.PI / 2 + (i * Math.PI) / n, q = i % 2 ? r * k : r; return `${(cx + q * Math.cos(a)).toFixed(1)},${(cy + q * Math.sin(a)).toFixed(1)}`; }).join(" ");
const heart = "M256 440 C60 310 60 120 170 110 C220 106 246 140 256 168 C266 140 292 106 342 110 C452 120 452 310 256 440 Z";
const word = (t, size, y = 256, fill = "#fff", x = 256) => `<text x="${x}" y="${y}" font-family="Anton" font-size="${size}" text-anchor="middle" dominant-baseline="central" fill="${fill}">${t}</text>`;

add("smile", "Smile", ["face", "happy"], face(`${eyes}<path d="M160 300 Q256 400 352 300" fill="none" ${line(16)}/>`));
add("laugh", "Laugh", ["face", "happy", "funny"], face(`<path d="M150 230 Q185 185 220 230 M292 230 Q327 185 362 230" fill="none" ${line(16)}/><path d="M150 285 H362 Q350 400 256 400 Q162 400 150 285 Z" fill="${INK}"/><path d="M190 372 Q256 325 322 372 Q256 410 190 372 Z" fill="#ef2f2f"/>`));
add("love-eyes", "In love", ["face", "love"], face(`<path d="M190 262 c-60-40-40-90-5-78 c15 5 5 0 8 14 c8-16 45-22 45 14 c0 20-20 36-48 50z" fill="#ef2f2f"/><path d="M322 262 c-60-40-40-90-5-78 c15 5 5 0 8 14 c8-16 45-22 45 14 c0 20-20 36-48 50z" fill="#ef2f2f"/><path d="M170 310 Q256 400 342 310" fill="none" ${line(16)}/>`));
add("cool", "Cool", ["face", "sunglasses"], face(`<path d="M110 190 H402 V215 Q395 280 330 280 Q275 280 268 215 H244 Q237 280 182 280 Q117 280 110 215 Z" fill="${INK}"/><path d="M190 335 Q270 380 330 325" fill="none" ${line(16)}/>`));
add("surprised", "Surprised", ["face", "wow"], face(`<circle cx="185" cy="215" r="34" fill="#fff" ${line(8)}/><circle cx="327" cy="215" r="34" fill="#fff" ${line(8)}/><circle cx="185" cy="215" r="12" fill="${INK}"/><circle cx="327" cy="215" r="12" fill="${INK}"/><ellipse cx="256" cy="345" rx="38" ry="48" fill="${INK}"/>`));
add("sad", "Sad", ["face"], face(`${eyes}<path d="M170 360 Q256 280 342 360" fill="none" ${line(16)}/><path d="M340 262 q32 46 0 62 q-32-16 0-62z" fill="#38bdf8"/>`, "#9cc9ff"));
add("heart", "Heart", ["love", "like"], `<path d="${heart}" fill="#ef2f2f" ${line()}/><g data-in="1"><path d="M150 210 Q150 165 190 155" fill="none" stroke="#fff" stroke-width="18" stroke-linecap="round" opacity="0.8"/></g>`);
add("broken-heart", "Broken heart", ["sad", "love"], `<path d="${heart}" fill="#8b1e3f" ${line()}/><g data-in="1"><path d="M256 165 L225 230 L285 275 L240 340 L256 435" fill="none" stroke="#fff" stroke-width="16" stroke-linejoin="round"/></g>`);
add("star", "Star", ["favorite", "rating"], `<polygon points="${star(256, 270, 210)}" fill="#ffc62b" ${line()}/>`);
add("sparkles", "Sparkles", ["shine", "new", "magic"], [[220, 280, 170], [400, 130, 80], [390, 390, 60]].map(([x, y, r]) => `<polygon points="${star(x, y, r, 0.28, 4)}" fill="#ffe066" ${line(8)}/>`).join(""));
add("fire", "Fire", ["hot", "trend"], `<path d="M256 60 C290 150 400 190 400 320 C400 410 335 455 256 455 C177 455 112 410 112 320 C112 250 160 225 165 160 C205 180 215 215 215 240 C250 200 265 130 256 60 Z" fill="#ff6b1a" ${line()}/><g data-in="1"><path d="M258 250 C275 300 325 315 325 372 C325 415 295 438 256 438 C217 438 187 415 187 372 C187 335 212 325 218 295 C240 305 252 285 258 250 Z" fill="#ffd23f"/></g>`);
add("lightning", "Lightning", ["energy", "fast"], `<polygon points="300,50 120,290 240,290 200,465 395,205 270,205" fill="#ffd60a" ${line()}/>`);
add("thumbs-up", "Thumbs up", ["like", "yes"], `<path d="M120 235 H185 V430 H120 Z" fill="#2563eb" ${line()}/><path d="M185 245 C235 215 245 160 245 105 C245 70 310 70 310 130 C310 170 295 200 292 215 H385 C425 215 430 262 400 275 C425 290 420 328 390 336 C410 352 400 385 372 390 C382 415 362 432 335 432 H235 C215 432 205 425 185 415 Z" fill="#ffd9b0" ${line()}/>`);
add("check", "Check mark", ["yes", "done", "correct"], `<circle cx="256" cy="256" r="190" fill="#22c55e" ${line()}/><g data-in="1"><path d="M165 262 L230 327 L352 190" fill="none" stroke="#fff" stroke-width="42" stroke-linecap="round" stroke-linejoin="round"/></g>`);
add("cross", "Cross", ["no", "wrong"], `<circle cx="256" cy="256" r="190" fill="#ef2f2f" ${line()}/><g data-in="1"><path d="M185 185 L327 327 M327 185 L185 327" fill="none" stroke="#fff" stroke-width="42" stroke-linecap="round"/></g>`);
add("question", "Question", ["why", "ask"], `<circle cx="256" cy="256" r="190" fill="#7c3aed" ${line()}/><g data-in="1">${word("?", 300, 262)}</g>`);
add("exclamation", "Attention", ["warning", "important"], `<path d="M256 70 L460 430 H52 Z" fill="#ffc62b" ${line(14)}/><g data-in="1"><path d="M256 190 V310" stroke="${INK}" stroke-width="38" stroke-linecap="round"/><circle cx="256" cy="372" r="22" fill="${INK}"/></g>`);
add("arrow-curved", "Curved arrow", ["pointer", "look"], `<path d="M95 400 C95 230 210 165 330 170 L320 95 L460 215 L340 330 L334 255 C245 250 190 290 175 400 Z" fill="#ef2f2f" ${line()}/>`);
add("arrow-down", "Arrow down", ["pointer", "link"], `<path d="M200 70 H312 V260 H410 L256 445 L102 260 H200 Z" fill="#ef2f2f" ${line()}/>`);
add("circle-mark", "Drawn circle", ["highlight", "marker"], `<path d="M330 95 C190 45 55 130 60 265 C66 400 220 455 345 415 C465 375 480 235 400 160 C345 108 240 90 150 135" fill="none" stroke="#ef2f2f" stroke-width="24" stroke-linecap="round"/>`, false);
add("underline", "Drawn underline", ["highlight", "marker"], `<path d="M40 270 C170 235 330 230 472 250 C360 262 250 278 165 305 C260 295 330 292 400 300" fill="none" stroke="#ef2f2f" stroke-width="22" stroke-linecap="round" stroke-linejoin="round"/>`, false);
add("speech", "Speech bubble", ["talk", "comment"], `<path d="M90 100 H422 Q450 100 450 130 V310 Q450 340 422 340 H250 L160 430 L170 340 H90 Q62 340 62 310 V130 Q62 100 90 100 Z" fill="#fff" ${line(12)}/><g data-in="1"><circle cx="170" cy="222" r="22" fill="${INK}"/><circle cx="256" cy="222" r="22" fill="${INK}"/><circle cx="342" cy="222" r="22" fill="${INK}"/></g>`);
add("thought", "Thought bubble", ["think", "idea"], `<path d="M150 320 C70 320 50 220 125 205 C115 120 225 85 275 140 C345 95 440 150 415 225 C470 265 440 330 370 325 C330 365 260 355 240 325 C215 345 170 345 150 320 Z" fill="#fff" ${line(12)}/><circle cx="160" cy="395" r="28" fill="#fff" ${line(10)}/><circle cx="105" cy="445" r="16" fill="#fff" ${line(8)}/>`);
add("idea", "Light bulb", ["idea", "tip"], `<path d="M256 60 C350 60 410 130 405 215 C400 280 345 305 335 365 H177 C167 305 112 280 107 215 C102 130 162 60 256 60 Z" fill="#ffe066" ${line()}/><path d="M182 385 H330 V415 H182 Z M205 430 H307 V455 H205 Z" fill="#a3a3ad" ${line(8)}/><g data-in="1"><path d="M215 350 L205 240 L256 275 L307 240 L297 350" fill="none" ${line(10)}/></g>`);
add("bell", "Bell", ["notification", "subscribe"], `<path d="M256 80 C340 80 370 150 372 230 C374 310 400 335 425 360 H87 C112 335 138 310 140 230 C142 150 172 80 256 80 Z" fill="#ffc62b" ${line()}/><circle cx="256" cy="66" r="22" fill="#ffc62b" ${line()}/><path d="M205 385 Q256 450 307 385 Z" fill="#c98a00" ${line()}/>`);
add("play", "Play", ["video", "button"], `<rect x="60" y="130" width="392" height="252" rx="62" fill="#ef2f2f" ${line()}/><g data-in="1"><path d="M215 192 L330 256 L215 320 Z" fill="#fff" stroke="#fff" stroke-width="14" stroke-linejoin="round"/></g>`);
add("camera", "Camera", ["photo", "video"], `<path d="M70 165 H165 L195 115 H317 L347 165 H442 Q460 165 460 185 V390 Q460 410 442 410 H70 Q52 410 52 390 V185 Q52 165 70 165 Z" fill="#3f3f46" ${line()}/><g data-in="1"><circle cx="256" cy="282" r="88" fill="#e4e4e7" ${line()}/><circle cx="256" cy="282" r="54" fill="#1d4ed8"/><circle cx="236" cy="262" r="15" fill="#fff" opacity="0.8"/><circle cx="405" cy="210" r="13" fill="#ef2f2f"/></g>`);
add("music", "Music note", ["song", "sound"], `<path d="M205 110 L410 70 V330 A55 45 0 1 1 365 288 V160 L250 183 V375 A55 45 0 1 1 205 333 Z" fill="#7c3aed" ${line()}/>`);
add("trophy", "Trophy", ["win", "award"], `<path d="M145 80 H367 V120 H440 C440 220 400 262 340 270 C325 300 300 318 282 325 V375 H330 V425 H182 V375 H230 V325 C212 318 187 300 172 270 C112 262 72 220 72 120 H145 Z" fill="#ffc62b" ${line()}/><g data-in="1"><polygon points="${star(256, 180, 58)}" fill="#fff"/></g>`);
add("dumbbell", "Dumbbell", ["gym", "training", "strong"], `<path d="M185 226 H327 V286 H185 Z" fill="#a3a3ad" ${line()}/><path d="M125 140 H185 V372 H125 Z M327 140 H387 V372 H327 Z" fill="#3f3f46" ${line()}/><path d="M75 185 H125 V327 H75 Z M387 185 H437 V327 H387 Z" fill="#ef2f2f" ${line()}/>`);
add("sun", "Sun", ["weather", "summer"], `<polygon points="${star(256, 256, 215, 0.72, 12)}" fill="#ff9f1c" ${line()}/><circle cx="256" cy="256" r="118" fill="#ffd23f" ${line()}/>`);
add("cloud", "Cloud", ["weather"], `<path d="M150 370 C60 370 55 250 145 245 C145 150 270 120 315 200 C395 175 445 250 405 300 C440 330 420 370 380 370 Z" fill="#e0f2fe" ${line()}/>`);
add("pin", "Map pin", ["place", "travel", "location"], `<path d="M256 460 C190 350 115 290 115 200 C115 115 180 60 256 60 C332 60 397 115 397 200 C397 290 322 350 256 460 Z" fill="#ef2f2f" ${line()}/><g data-in="1"><circle cx="256" cy="198" r="58" fill="#fff"/></g>`);
add("new", "New", ["label", "sale"], `<polygon points="${star(256, 256, 220, 0.8, 14)}" fill="#ef2f2f" ${line()}/><g data-in="1">${word("NEW", 150, 262)}</g>`);
add("sale", "Sale", ["label", "shop"], `<path d="M60 150 H452 V230 A30 30 0 0 0 452 290 V362 H60 V290 A30 30 0 0 0 60 230 Z" fill="#ffd60a" ${line()}/><g data-in="1">${word("SALE", 150, 262, INK)}</g>`);
add("wow", "Wow", ["comic", "label"], `<polygon points="${star(256, 256, 235, 0.62, 11)}" fill="#38bdf8" ${line()}/><g data-in="1">${word("WOW!", 125, 262)}</g>`);

writeFileSync(new URL("../presets/stickers.json", import.meta.url), "[\n" + list.map((s) => JSON.stringify(s)).join(",\n") + "\n]\n");
console.log(`${list.length} stickers`);
