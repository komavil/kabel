/**
 * Oracle de kabel-core : fait produire par le code TypeScript de référence (niimbluelib 0.50.0, render.ts,
 * qrcode-generator, JsBarcode) les sorties exactes que le crate Rust doit reproduire, et les écrit dans
 * core/tests/fixtures/oracle.json.
 *
 * - Protocole : un faux client niimbluelib joue une D110 (réponses déterministes), on enregistre chaque paquet
 *   envoyé et la réponse rendue, pour la connexion (connectNegotiate + fetchPrinterInfo + fetchRfidInfo) puis
 *   l'impression telle que src/printer.ts la fait (newPrintTask « D110 » → printInit → printPage ×n →
 *   waitForPageFinished → waitForFinished → printEnd, puis la lecture RFID déclenchée par « printend »).
 * - Rendu : étiquettes des modèles fournis rendues par render.ts (@napi-rs/canvas), en bits compactés.
 * - Codes : matrices QR et modules Code128.
 *
 * Lancer depuis kabel/ :
 *   . scripts/env-app.sh && npx vitest run --config core/tests/oracle/vitest.config.mjs
 */
import { it } from "vitest";
import { mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  ConnectEvent,
  DisconnectEvent,
  ImageEncoder,
  LabelType,
  NiimbotAbstractClient,
  NiimbotPacket,
  PageColorType,
  type ConnectionInfo,
  type ImageSource,
  type PrintDirection,
} from "@mmote/niimbluelib";
import { BUILTIN_TEMPLATES } from "../../../src/templates";
import { exampleValues } from "../../../src/fields";
import { packBits, printImage, renderLabel } from "../../../src/render";
import { incrementRows, tokenAt } from "../../../src/series";
import { code128Modules, qrMatrix } from "../../../src/codes";
import type { Template, Values } from "../../../src/types";
import { env } from "../../../tests/helpers";

const OUT = fileURLToPath(new URL("../fixtures/oracle.json", import.meta.url));

const hex = (b: Uint8Array | number[]) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");

interface Bitmap {
  width: number;
  height: number;
  /** Lignes compactées, 8 points par octet, bit fort à gauche (packBits). */
  hex: string;
}

function bitmapOf(canvas: Parameters<typeof packBits>[0]): Bitmap {
  const p = packBits(canvas);
  return { width: p.width, height: p.height, hex: hex(p.data) };
}

function synth(width: number, height: number, black: (x: number, y: number) => boolean): Bitmap {
  const bpr = Math.ceil(width / 8);
  const data = new Uint8Array(bpr * height);
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) if (black(x, y)) data[y * bpr + (x >> 3)] |= 0x80 >> (x & 7);
  return { width, height, hex: hex(data) };
}

function isBlack(b: Bitmap, x: number, y: number): boolean {
  const bpr = Math.ceil(b.width / 8);
  const byte = parseInt(b.hex.slice((y * bpr + (x >> 3)) * 2, (y * bpr + (x >> 3)) * 2 + 2), 16);
  return (byte & (0x80 >> (x & 7))) !== 0;
}

/** Même lecture des points que CanvasImageSource de niimbluelib (rotation « left » comprise). */
function sourceOf(b: Bitmap): ImageSource {
  return {
    width: b.width,
    height: b.height,
    getPixelColor(x: number, y: number, dir: PrintDirection = "left") {
      let px = x;
      let py = y;
      if (dir === "left") {
        px = y;
        py = b.height - 1 - x;
      }
      if (px < 0 || py < 0 || px >= b.width || py >= b.height) return 0;
      return isBlack(b, px, py) ? 0x000000 : 0xffffff;
    },
  };
}

interface Options {
  connectResult: number;
  heartbeatInfo: boolean;
  errorOnPageStart?: boolean;
}

const pkt = (cmd: number, data: number[]) => new NiimbotPacket(cmd, data).toBytes();
const NOT_SUPPORTED = () => pkt(0x00, [0x01]);

/** Fausse D110 : réponses déterministes, journal de chaque paquet envoyé et de la réponse rendue. */
class OracleD110 extends NiimbotAbstractClient {
  connected = false;
  transcript: { tx: string; rx: string | null }[] = [];
  private quantity = 1;
  private done = 0;
  private target = 0;
  private polls = 0;

  constructor(private readonly opt: Options) {
    super();
    this.setHeartbeatAutoStart(false);
    this.setPacketInterval(0);
  }

  private respond(raw: Uint8Array): Uint8Array | null {
    const d = raw[0] === 0x03 ? raw.slice(1) : raw;
    const cmd = d[2];
    const data = Array.from(d.slice(4, 4 + d[3]));
    switch (cmd) {
      case 0xc1:
        return pkt(0xc2, [this.opt.connectResult]);
      case 0xa5: // PrinterStatusData : octets 11-12 = 2,50 → n = 250 → protocole 3
        return pkt(0xb5, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 50]);
      case 0x40:
        switch (data[0]) {
          case 8:
            return pkt(0x48, [0x09, 0x00]);
          case 11:
            return pkt(0x4b, Array.from(new TextEncoder().encode("H1234567")));
          case 13:
            return pkt(0x4d, [0x01, 0x02, 0x03, 0x04, 0x05, 0x06]);
          case 10:
            return pkt(0x4a, [3]);
          case 7:
            return pkt(0x47, [2]);
          case 12:
            return pkt(0x4c, [0x01, 0x2c]);
          case 9:
            return pkt(0x49, [0x05, 0x1e]);
          default:
            return NOT_SUPPORTED();
        }
      case 0x58:
        return pkt(0x68, [0x01, data[1], data[1] === 1 ? 1 : 0]);
      case 0xdc:
        if (data[0] === 3 && this.opt.heartbeatInfo) return pkt(0xdf, [0x01, 0x2c, 0x05, 0x1e, 0x00, 0x60, 0x02, 0x00, 0x01, 0x00]);
        return NOT_SUPPORTED();
      case 0x1a:
        return pkt(0x1b, [0x00]);
      case 0x21:
        return pkt(0x31, [1]);
      case 0x23:
        return pkt(0x33, [1]);
      case 0x01:
        return pkt(0x02, [1]);
      case 0x20:
        return pkt(0x30, [1]);
      case 0x03:
        return this.opt.errorOnPageStart ? pkt(0xdb, [1]) : pkt(0x04, [1]);
      case 0x13:
        return pkt(0x14, [1]);
      case 0x15:
        this.quantity = (data[0] << 8) | data[1];
        return pkt(0x16, [1]);
      case 0x83:
      case 0x84:
      case 0x85:
        return null;
      case 0xe3:
        this.done = this.target;
        this.target += this.quantity;
        this.polls = 0;
        return pkt(0xe4, [1]);
      case 0xa3: {
        this.polls++;
        const [page, p, f] = this.polls === 1 ? [this.done, 40, 0] : [this.target, 100, 100];
        return pkt(0xb3, [page >> 8, page & 0xff, p, f]);
      }
      case 0xf3:
        return pkt(0xf4, [1]);
      default:
        return NOT_SUPPORTED();
    }
  }

  async connect(): Promise<ConnectionInfo> {
    this.connected = true;
    await this.negotiateAndGetPrinterInfo(() => (this.connected = false));
    const result = { deviceName: "D110-oracle", result: this.printerInfo.connectResult ?? 90 };
    this.emit("connect", new ConnectEvent(result));
    return result;
  }

  async disconnect(): Promise<void> {
    this.connected = false;
    this.emit("disconnect", new DisconnectEvent());
  }

  isConnected(): boolean {
    return this.connected;
  }

  async sendRaw(data: Uint8Array, force?: boolean): Promise<void> {
    const send = async () => {
      const rx = this.respond(data);
      this.transcript.push({ tx: hex(data), rx: rx ? hex(rx) : null });
      if (rx) setTimeout(() => this.processRawPacket(rx), 1);
    };
    if (force) await send();
    else await (this as unknown as { mutex: { runExclusive(f: () => Promise<void>): Promise<void> } }).mutex.runExclusive(send);
  }

  getType() {
    return "serial" as const;
  }
}

interface Scenario {
  name: string;
  options: Options;
  pages: Bitmap[];
  copies: number;
  density: number;
}

/** Déroulé de src/printer.ts (connect puis print), sur la fausse D110. */
async function run(s: Scenario) {
  const c = new OracleD110(s.options);
  await c.connect();
  const connectPackets = c.transcript.length;
  const meta = c.getModelMetadata();
  const taskName = c.getPrintTaskType() ?? "D110";
  const direction = meta?.printDirection ?? "left";
  const total = s.pages.length * s.copies;
  const rfidDone = new Promise<void>((resolve) => c.once("rfidinfofetched", () => resolve()));
  c.stopHeartbeat();
  let error: unknown = null;
  let ended = false;
  const task = c.protocol.newPrintTask(taskName, {
    totalPages: total,
    density: s.density,
    labelType: LabelType.WithGaps,
    pageColor: PageColorType.SingleColor,
    statusPollIntervalMs: 100,
    statusTimeoutMs: 8_000,
  });
  try {
    await task.printInit();
    for (const page of s.pages) {
      await task.printPage(ImageEncoder.encode(sourceOf(page), PageColorType.SingleColor, direction), s.copies);
      await task.waitForPageFinished();
    }
    await task.waitForFinished();
  } catch (e) {
    error = e;
  } finally {
    try {
      await task.printEnd();
      ended = true;
    } catch (e) {
      error = e;
    }
  }
  if (ended) await rfidDone;
  await new Promise((r) => setTimeout(r, 20));
  const info = c.getPrinterInfo();
  return {
    ...s,
    model: meta?.model ?? null,
    printTask: taskName,
    printerInfo: {
      connectResult: info.connectResult ?? null,
      protocolVersion: info.protocolVersion ?? null,
      modelId: info.modelId ?? null,
      serial: info.serial ?? null,
      mac: info.mac ?? null,
      batteryPercents: info.batteryPercents ?? null,
      printheadWidth: info.printheadWidth ?? null,
      hardwareVersion: info.hardwareVersion ?? null,
      softwareVersion: info.softwareVersion ?? null,
      autoShutdownTime: info.settings.autoShutdownTime,
      connectionSound: info.settings.connectionSound,
      powerSound: info.settings.powerSound,
    },
    connectPackets,
    transcript: c.transcript,
    error: error ? String((error as Error).message) : null,
  };
}

const byId = (id: string) => BUILTIN_TEMPLATES.find((t) => t.id === id)!;

function page(t: Template, v: Values): Bitmap {
  const { canvas } = renderLabel(t, v, env);
  return bitmapOf(printImage(canvas, t.size, env, 96));
}

it("génère core/tests/fixtures/oracle.json", async () => {
  // Rendu TS des modèles fournis (étiquette entière, avant découpe de la bande)
  // Modèle d'essai : toutes les icônes, flèches, cadres (arrondi ou non), lignes (droites et oblique), texte inversé.
  const essai: Template = {
    schema: "kabel/1",
    id: "essai-elements",
    name: "Essai",
    size: { widthMm: 12, lengthMm: 60, kind: "rect" },
    fields: [{ key: "nom", label: "Nom", example: "srv-app-01" }],
    elements: [
      ...(["serveur", "switch", "cable", "eclair", "prise", "attention", "reseau", "baie"] as const).map((icon, i) => ({ type: "icon" as const, id: `i${i}`, x: 1 + i * 4, y: 0.5, size: 3.5, icon })),
      { type: "arrow", id: "a1", x: 34, y: 0.5, w: 6, h: 3, dir: "right" },
      { type: "arrow", id: "a2", x: 41, y: 0.5, w: 6, h: 3, dir: "left" },
      { type: "frame", id: "f1", x: 48, y: 0.5, w: 11, h: 5, t: 0.4, r: 1.5 },
      { type: "frame", id: "f2", x: 49, y: 6, w: 10, h: 5, t: 0.3 },
      { type: "line", id: "l1", x1: 1, y1: 5, x2: 33, y2: 5, t: 0.3 },
      { type: "line", id: "l2", x1: 34, y1: 4, x2: 34, y2: 11, t: 0.2 },
      { type: "line", id: "l3", x1: 36, y1: 5, x2: 47, y2: 11, t: 0.4 },
      { type: "text", id: "t1", x: 1, y: 6, w: 32, h: 5, text: "{nom}", align: "left", bold: true, invert: true },
      { type: "text", id: "t2", x: 50, y: 1, w: 8, h: 4, text: "A/B", align: "center", bold: false },
    ],
  };
  const renders = [...BUILTIN_TEMPLATES, essai].map((t) => {
    const values = exampleValues(t);
    const r = renderLabel(t, values, env);
    return { id: t.id, template: t, values, warnings: r.warnings, bitmap: bitmapOf(r.canvas) };
  });

  const port = byId("builtin-port");
  const portRows = incrementRows({ ...exampleValues(port), port: "Gi1/0/1" }, "port", tokenAt("Gi1/0/1", 7)!, "3");

  const scenarios: Scenario[] = [
    { name: "serveur-v3", options: { connectResult: 3, heartbeatInfo: true }, pages: [page(byId("builtin-serveur"), exampleValues(byId("builtin-serveur")))], copies: 2, density: 2 },
    { name: "drapeau-v1-densite3", options: { connectResult: 1, heartbeatInfo: true }, pages: [page(byId("builtin-drapeau"), exampleValues(byId("builtin-drapeau")))], copies: 1, density: 3 },
    { name: "lot-ports", options: { connectResult: 3, heartbeatInfo: true }, pages: portRows.map((r) => page(port, r)), copies: 1, density: 2 },
    { name: "code-barres-14x50", options: { connectResult: 2, heartbeatInfo: true }, pages: [page(byId("builtin-serveur-14x50"), exampleValues(byId("builtin-serveur-14x50")))], copies: 1, density: 2 },
    {
      name: "synthetique-sans-largeur-tete",
      options: { connectResult: 1, heartbeatInfo: false },
      pages: [
        synth(40, 96, (x, y) => (x * 7 + y * 3) % 61 === 0),
        synth(30, 96, () => false),
        synth(16, 96, () => true),
        synth(300, 50, (x, y) => ((x * 2654435761 + y * 40503) >>> 7) % 5 === 0),
      ],
      copies: 3,
      density: 1,
    },
    {
      name: "synthetique-avec-tete",
      options: { connectResult: 3, heartbeatInfo: true },
      pages: [synth(40, 96, (x, y) => (x * 7 + y * 3) % 61 === 0), synth(250, 96, (x, y) => ((x * 2654435761 + y * 40503) >>> 7) % 3 === 0)],
      copies: 1,
      density: 2,
    },
    { name: "erreur-capot-ouvert", options: { connectResult: 3, heartbeatInfo: true, errorOnPageStart: true }, pages: [page(byId("builtin-pdu"), exampleValues(byId("builtin-pdu")))], copies: 1, density: 2 },
  ];
  const protocol = [];
  for (const s of scenarios) protocol.push(await run(s));

  const qrTexts = ["srv-app-02", "srv-app-01 10.0.0.11 7XK2J53", "HELLO WORLD 12345", "Câble é ü €", "x".repeat(120), "0123456789".repeat(30)];
  const qr = qrTexts.map((text) => ({ text, rows: qrMatrix(text).map((r) => r.map((b) => (b ? "1" : "0")).join("")) }));

  const c128Texts = ["7XK2J53", "1234", "12345", "123456789012", "AB12345678cd", "a\tb", "ABCDEFabcdef", "Gi1/0/12", "x1234y", "00", "A", "aBcD\u0001e", "é", "É", "Ñ"];
  const code128 = c128Texts.map((text) => {
    try {
      return { text, modules: code128Modules(text), error: null };
    } catch (e) {
      return { text, modules: null, error: (e as Error).message };
    }
  });

  mkdirSync(fileURLToPath(new URL("../fixtures", import.meta.url)), { recursive: true });
  writeFileSync(OUT, JSON.stringify({ generator: "core/tests/oracle/oracle.gen.ts", niimbluelib: "0.50.0", renders, protocol, qr, code128 }) + "\n");
});
