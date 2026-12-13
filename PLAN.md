# Rigflow: Rencana Pengembangan End-to-End

> **Rigflow** = sistem auto-rigging karakter VTuber 2D: **1 gambar anime → model rig siap pakai** (format Inochi2D), dengan runtime & tooling berbasis **Rust**.

Dokumen ini adalah rencana kerja utama. Update checklist di setiap fase seiring progres.

---

## Daftar Isi
1. [Visi & Target](#1-visi--target)
2. [Keputusan Arsitektur](#2-keputusan-arsitektur)
3. [Kondisi Environment](#3-kondisi-environment)
4. [Arsitektur Pipeline](#4-arsitektur-pipeline)
5. [Struktur Repo](#5-struktur-repo)
6. [Format Data Antar Tahap](#6-format-data-antar-tahap)
7. [Peta Layer → Rig](#7-peta-layer--rig)
8. [Set Parameter](#8-set-parameter)
9. [Fase Pengerjaan](#9-fase-pengerjaan)
10. [Strategi Testing](#10-strategi-testing)
11. [Risiko & Mitigasi](#11-risiko--mitigasi)
12. [Lisensi & Credit](#12-lisensi--credit)
13. [Peta Referensi di `refs/`](#13-peta-referensi-di-refs)
14. [Pertanyaan Terbuka](#14-pertanyaan-terbuka)
15. [Langkah Berikutnya](#15-langkah-berikutnya)

---

## 1. Visi & Target

### Visi
User upload **satu ilustrasi karakter anime** → Rigflow menghasilkan **puppet Inochi2D (`.inx`)** yang bisa langsung dipakai streaming (kedip, lip-sync, gerak kepala, napas, physics rambut), plus editor untuk koreksi manual.

### Target per versi
| Versi | Input | Output | Kualitas |
|---|---|---|---|
| **v0.1 (MVP)** | PSD ber-layer (hasil See-through atau buatan artis) | `.inx` dengan kedip, mulut, mata, alis, kepala (parallax), napas, physics rambut | Rule-based, "cukup layak" |
| **v0.2** | 1 gambar PNG | Sama, otomatis end-to-end (`rigflow bake`) | Rule-based + inpainting mulut/mata |
| **v0.3** | 1 gambar PNG | Gerak kepala kualitas tinggi via *neural teacher + ARAP fitting* + Auto-QA | Mendekati rig manual |
| **v1.0** | 1 gambar PNG | + Editor koreksi, renderer wgpu, demo web (WASM) | Siap dipakai publik |

### Non-goal (sengaja TIDAK dikerjakan dulu)
- ❌ Animasi full-body (jalan/lari). Fokus **VTuber setengah badan**.
- ❌ Output format Live2D `.moc3` (proprietary, risiko lisensi).
- ❌ Training model AI dari nol. Pakai model yang sudah ada dulu.
- ❌ Bikin face tracker sendiri di awal. Pakai Inochi Session untuk tracking sampai Fase 5.

---

## 2. Keputusan Arsitektur

| # | Keputusan | Alasan |
|---|---|---|
| D1 | **Pendekatan hybrid**: AI untuk dekomposisi layer (offline), rig eksplisit untuk runtime | Ringan saat live, bisa diedit, kompatibel ekosistem VTuber |
| D2 | **Format output: Inochi2D (`.inp`/`.inx`)** | Format terbuka, BSD-2, bisa dites langsung di Inochi Session |
| D3 | **Export lewat `inox2d::formats::inp::dump_to_inp`** | inox2d sudah punya writer: folder `payload.json` + `textures/*.png` → file `.inp`/`.inx`. Kita cukup generate folder itu |
| D4 | **Dekomposisi layer: See-through (V3, 23 tag)** sebagai proses eksternal | SOTA, Apache-2.0, output PSD standar |
| D5 | **Rust untuk semua kecuali model AI berat** | Model diffusion butuh PyTorch/CUDA. Rust dipakai untuk ingest, mesh, rig, export, preview, dan solver |
| D6 | **Python worker terpisah (`ml-worker/`, dikelola `uv`)** | Isolasi dependensi berat. Komunikasi lewat file/CLI dulu, HTTP nanti |
| D7 | **Preview awal pakai `inox2d-opengl` + `egui`**, wgpu belakangan | Cepat jalan. OpenGL di macOS sudah deprecated tapi masih berfungsi (max 4.1) |
| D8 | **Hindari fitur MeshGroup** di output | inox2d belum mendukung MeshGroup |
| D9 | **rig-c/parts sebagai referensi algoritma, bukan dependensi** | Bahasanya TypeScript/Bun dengan target Spine. Kita ambil idenya (assemble, automesh, depth, seams) dan tulis ulang di Rust |

---

## 3. Kondisi Environment

Hasil pengecekan mesin dev saat ini:

| Item | Status |
|---|---|
| Mesin | Apple **M4**, RAM **16 GB** (unified) |
| Rust | ✅ `rustc 1.99.1` + cargo |
| Python | ✅ 3.12 + ✅ `uv` |
| Bun | ❌ belum ada (hanya perlu kalau mau menjalankan `refs/parts`) |
| git-lfs | ❌ belum ada (mungkin perlu untuk sample model/weights) |
| CUDA GPU | ❌ tidak ada (Mac) |

> ⚠️ **See-through butuh GPU NVIDIA/CUDA** (~12–16 GB VRAM default, ~8 GB dengan mode NF4/blockswap). **Tidak bisa jalan lokal di Mac.** Opsi:
> 1. **Hugging Face Space** `24yearsold/see-through-demo`: gratis, 1–2 kali/hari, ±2–3 menit per gambar (1280 px)
> 2. **ModelScope Studio** `ljsabc/See-Through`: gratis, resolusi sedikit lebih tinggi
> 3. **Sewa GPU cloud** (RunPod / Vast.ai / Colab) untuk batch & otomasi
>
> Untuk Fase 0–5, cukup pakai opsi 1/2 secara manual untuk membuat sample PSD.

---

## 4. Arsitektur Pipeline

```mermaid
flowchart TD
    IMG["Gambar PNG"] --> PRE["Preprocess<br/>crop, padding putih, head crop"]
    PRE --> ST["See-through (ml-worker / HF Space)<br/>run full + run kepala"]
    ST --> PSD["PSD 23 layer + depth"]
    PSD2["PSD buatan artis"] --> ING
    PSD --> ING["rigflow-ingest<br/>PSD → LayerBundle"]
    ING --> MESH["rigflow-mesh<br/>kontur → CDT adaptif"]
    MESH --> RIG["rigflow-rig<br/>node tree, parameter, keyform, physics"]
    RIG --> TEACH["(Fase 7) Neural teacher + ARAP fitting"]
    TEACH --> RIG
    RIG --> QA["rigflow-qa<br/>bolong, segitiga terbalik, identitas"]
    QA -->|gagal| RIG
    QA -->|lulus| EXP["rigflow-export<br/>payload.json + textures → .inx"]
    EXP --> SESSION["Inochi Session<br/>(tracking + streaming)"]
    EXP --> STUDIO["rigflow-studio<br/>preview + editor"]
```

---

## 5. Struktur Repo

```
Rigflow/
├── PLAN.md                  # dokumen ini
├── README.md
├── Cargo.toml               # workspace
├── crates/
│   ├── rigflow-core/        # tipe data: LayerBundle, RigIR, Param, Keyform, Tag
│   ├── rigflow-ingest/      # PSD → LayerBundle (crate `psd`), split kiri/kanan
│   ├── rigflow-mesh/        # kontur alpha, simplifikasi, CDT adaptif (`spade`)
│   ├── rigflow-rig/         # auto-rig rule-based: hierarki, keyform, physics
│   ├── rigflow-export/      # RigIR → folder dump Inochi2D → .inx
│   ├── rigflow-qa/          # metrik kualitas & render grid
│   ├── rigflow-solve/       # (Fase 7) ARAP + least-squares (`faer`)
│   └── rigflow-vision/      # (Fase 5/7) inference ONNX (`ort`)
├── apps/
│   ├── rigflow-cli/         # `rigflow ingest | mesh | rig | export | bake`
│   └── rigflow-studio/      # preview slider (egui + inox2d-opengl)
├── ml-worker/               # Python (uv): runner See-through, LaMa, THA4, RAFT
├── samples/                 # gambar & PSD uji (cek lisensi sebelum commit!)
├── docs/                    # catatan desain, format, hasil eksperimen
└── refs/                    # repo referensi (gitignored, read-only)
    ├── inox2d/
    ├── see-through/
    └── parts/
```

**Dependensi inox2d:** mulai dengan `path = "refs/inox2d/inox2d"` untuk eksperimen. Begitu perlu modifikasi, fork ke GitHub kamu lalu pakai `git = "..."`.

---

## 6. Format Data Antar Tahap

### 6.1 LayerBundle (output ingest)
Folder hasil `rigflow ingest`:
```
bundle/
├── bundle.json
└── layers/
    ├── 00_back_hair.png
    ├── 01_face.png
    ├── 02_eyewhite_L.png
    └── ...
```
`bundle.json` (draf):
```json
{
  "version": 1,
  "source": { "kind": "see-through-v3", "file": "char.psd", "size": [1280, 1280] },
  "head_box": [420, 120, 860, 560],
  "layers": [
    {
      "id": "eyewhite_L",
      "tag": "eyewhite",
      "side": "L",
      "file": "layers/02_eyewhite_L.png",
      "bbox": [610, 330, 700, 380],
      "draw_order": 12,
      "depth_mean": 0.42,
      "visible_area": 3120
    }
  ]
}
```

### 6.2 RigIR (representasi internal rig)
Struktur Rust di `rigflow-core`, kira-kira:
- `Node { id, name, kind: Part | Composite | Group | SimplePhysics, transform, children }`
- `Part { mesh: Mesh { verts, uvs, indices }, texture, mask_sources, z }`
- `Param { name, axes: 1 | 2, min, max, default, bindings }`
- `Binding { node, target: Deform | TransformX | ..., keyforms: grid of values }`

RigIR sengaja **dekat dengan model Inochi2D** supaya export-nya tipis. Pelajari struktur di `refs/inox2d/inox2d/src/formats/payload.rs` dan `src/puppet.rs`.

### 6.3 Export
RigIR → folder `payload.json` + `textures/000.png ...` → `dump_to_inp()` → `char.inx`.
Validasi: `cargo run -p inox2d --features owo --example parse-inp char.inx`, lalu render di `render-opengl` dan buka di **Inochi Session**.

---

## 7. Peta Layer → Rig

See-through V3 menghasilkan tag berikut (`refs/see-through/common/live2d/scrap_model.py`, `VALID_BODY_PARTS_V3`):

| Tag See-through | Grup Rig | Perilaku | Catatan |
|---|---|---|---|
| `back hair` | Head › HairBack | Parallax **terbalik/kecil** saat nengok, physics | Paling belakang |
| `face` | Head › Face | Basis warp kepala | Jangkar utama |
| `front hair` | Head › HairFront | Parallax **paling besar**, physics | Di depan semua bagian wajah |
| `eyewhite` (L/R) | Head › Eye L/R | Squash saat kedip, **mask** untuk iris | Perlu split kiri/kanan |
| `irides` (L/R) | Head › Eye L/R › Iris | Translate (EyeBall), di-clip oleh eyewhite | Split kiri/kanan |
| `eyelash` (L/R) | Head › Eye L/R | Kelopak turun saat kedip | Split kiri/kanan |
| `eyebrow` (L/R) | Head › Brow L/R | Naik/turun | Split kiri/kanan |
| `nose` | Head › Face | Parallax kecil | |
| `mouth` | Head › Mouth | Open/Form | ⚠️ Tidak ada layer **rongga mulut**, jadi harus digenerate |
| `ears`, `earwear` | Head | Ikut kepala, parallax sesuai depth | |
| `headwear`, `eyewear` | Head | Ikut kepala, parallax sesuai depth | |
| `neck`, `neckwear` | Body › Neck | Sedikit ikut kepala | |
| `topwear`, `handwear` | Body | BodyAngle, Breath | |
| `bottomwear`, `legwear`, `footwear` | Body | Statis/BodyAngle | Sering terpotong di VTuber setengah badan |
| `tail`, `wings` | Body | Physics opsional | |
| `objects` | Body | Statis | |

**Split kiri/kanan:** pakai *connected components* + posisi relatif terhadap garis tengah wajah. Referensi: `refs/see-through/inference/scripts/heuristic_partseg.py` (mode `seg_wlr`).

**Gap yang harus ditangani:**
- **Rongga mulut**: generate layer gelap + lidah/gigi sederhana di belakang `mouth`, atau inpaint (LaMa, ada di `see-through/inference/scripts/infer_lama.py`), atau *alternate drawings* (visemes) seperti di `parts`.
- **Mata tertutup**: kedip dibuat dengan squash `eyelash` + `eyewhite` + `irides` ke garis kelopak bawah. Opsional: generate garis mata tertutup.
- **Kulit di balik poni/rambut**: sudah di-inpaint oleh See-through (amodal completion).

---

## 8. Set Parameter

Parameter v0.1 (nama final **harus dicocokkan dengan binding tracking Inochi Session**, verifikasi di Fase 0):

| Parameter | Tipe | Range | Target |
|---|---|---|---|
| Head Yaw/Pitch | 2D | [-1, 1]² | Warp seluruh grup Head, parallax per depth |
| Head Roll | 1D | [-1, 1] | Rotasi grup Head di pivot leher |
| Eye L/R Blink | 1D | [0, 1] | Deform eyelash/eyewhite/iris |
| Eye Gaze X/Y | 2D | [-1, 1]² | Translate iris (di-clip eyewhite) |
| Brow L/R Y | 1D | [-1, 1] | Translate/deform alis |
| Mouth Open | 1D | [0, 1] | Deform mouth + reveal rongga mulut |
| Mouth Form | 1D | [-1, 1] | Senyum ↔ cemberut |
| Body Yaw/Roll | 1D/2D | [-1, 1] | Grup Body |
| Breath | 1D | [0, 1] | Warp dada/bahu (loop) |
| Physics hair | – | – | Node SimplePhysics (pendulum) di grup rambut |

---

## 9. Fase Pengerjaan

> Estimasi untuk **1 orang, part-time (~10–15 jam/minggu)**. Sesuaikan dengan ritme kamu.

### Fase 0: Setup & Riset (± 1 minggu)
**Tujuan:** environment jalan, paham format Inochi2D, punya sample data.
- [ ] `git init`, `.gitignore` (`refs/`, `target/`, `samples/private/`, `.venv/`)
- [ ] Buat Cargo workspace kosong + `rigflow-core` + `rigflow-cli`
- [ ] Build & jalankan `refs/inox2d` example `render-opengl` dengan model contoh Inochi2D (Aka/Midori)
- [ ] Jalankan `parse-inp --features owo` untuk melihat struktur node/param model contoh
- [ ] Baca `payload.rs`, `puppet.rs`, `params.rs`, `render/deform_stack.rs`, lalu tulis ringkasan di `docs/inochi2d-format.md`
- [ ] Install **Inochi Session**, load model contoh, catat nama parameter yang di-bind tracking
- [ ] Generate **3–5 sample PSD** via HF Space/ModelScope See-through (karakter setengah badan, menghadap depan)
- [ ] Baca `refs/parts/docs/PAINTING.md`, `DEPTH.md`, `AUTHORING.md`, lalu catat syarat gambar input yang baik

**Selesai jika:** model contoh tampil di inox2d, 3+ sample PSD tersedia, dan `docs/inochi2d-format.md` sudah ada.

### Fase 1: Ingest, PSD → LayerBundle (± 1 minggu)
- [x] Parse PSD dengan crate `psd` (nama layer, posisi, piksel RGBA)
- [x] Mapping nama layer See-through → `Tag` enum (23 tag V3 + `Unknown`)
- [x] Mapping nama layer PSD artis (heuristik nama: "eye_l", "mata kiri", dll.) + override via file config
- [x] Split kiri/kanan untuk tag mata & alis
- [x] Hitung bbox, area terlihat, draw order, crop ke bbox
- [x] Tulis `bundle.json` + PNG per layer
- [x] CLI: `rigflow ingest char.psd -o bundle/`
- [x] Debug output: contact sheet PNG semua layer + label

**Selesai jika:** semua sample PSD ter-ingest tanpa error dan contact sheet terlihat benar.

### Fase 2: Mesh Generation (± 1–2 minggu)
- [ ] Ekstrak kontur alpha (threshold, marching squares, dukung lubang & multi-island)
- [ ] Simplifikasi kontur (Douglas–Peucker, toleransi relatif ukuran layer)
- [ ] Titik interior adaptif: rapat di area mata/mulut/alis, renggang di area lain
- [ ] Constrained Delaunay (`spade`), buang segitiga di luar alpha
- [ ] Metrik kualitas: sudut minimum, jumlah vertex per layer (budget)
- [ ] Debug: overlay wireframe di atas tekstur (PNG)
- [ ] Unit test: bentuk sintetis (lingkaran, donat, bentuk L)

**Selesai jika:** semua layer sample punya mesh rapi, tanpa segitiga di luar alpha, dan jumlah vertex wajar (< ~300 per layer kecil).

### Fase 3: RigIR + Export Statis (± 2 minggu)
- [ ] Definisikan RigIR di `rigflow-core`
- [ ] Bangun node tree: Root → Body → Neck → Head → (Face, Eyes, Brows, Mouth, Hair…)
- [ ] Tekstur + UV + z-order dari `draw_order`
- [ ] Mask: iris di-clip oleh eyewhite
- [ ] Writer `payload.json` (ikuti skema hasil studi Fase 0) + `textures/`
- [ ] Panggil `dump_to_inp` → `.inx`
- [ ] Round-trip test: export → `parse_inp` → bandingkan jumlah node/part
- [ ] CLI: `rigflow export bundle/ -o char.inx`

**Selesai jika:** puppet statis tampil **identik dengan gambar asli** di inox2d `render-opengl` **dan** di Inochi Session.

### Fase 4: Auto-Rig Rule-Based → 🎯 MVP v0.1 (± 2–3 minggu)
- [ ] Deteksi geometri dari layer: pusat & radius iris, garis kelopak (dari `eyelash`), sudut & kontur mulut, pivot leher, proxy elipsoid kepala
- [ ] **Blink**: keyform squash eyelash/eyewhite/iris ke garis kelopak bawah
- [ ] **Gaze**: translate iris, dibatasi area eyewhite
- [ ] **Brow**: translate + sedikit rotasi
- [ ] **Mouth Open/Form**: deform mulut + layer rongga mulut sederhana
- [ ] **Head Yaw/Pitch**: parallax per layer berbasis depth (proyeksi ke elipsoid → rotasi → proyeksi balik), 3×3 keyform grid
- [ ] **Head Roll**: rotasi di pivot leher
- [ ] **Body + Breath**
- [ ] **Physics rambut**: node SimplePhysics, panjang/kekakuan dari ukuran layer
- [ ] CLI: `rigflow rig bundle/ -o rig/` dan `rigflow build char.psd -o char.inx` (ingest → mesh → rig → export)

**Selesai jika:** `.inx` hasil otomatis dari sample PSD bisa **di-tracking webcam di Inochi Session** dan kedip, mulut, nengok, napas, serta rambut bergerak tanpa bolong mencolok. **= MVP v0.1** 🎉

### Fase 5: Rigflow Studio, Preview & Tracking (± 2–3 minggu)
- [ ] App `egui` + render inox2d-opengl (glow) di dalam window
- [ ] Panel slider untuk semua parameter
- [ ] Toggle overlay wireframe & bone/pivot
- [ ] Hot-reload: ubah config → rebuild rig → refresh preview
- [ ] (Opsional) Tracking webcam sendiri: MediaPipe Face Landmarker (ONNX) via `ort` (CoreML), One Euro Filter
- [ ] (Opsional) Lip-sync dari mic (`cpal`, RMS → Mouth Open)

**Selesai jika:** bisa membuka `.inx`, menggerakkan semua parameter dengan slider, dan melihat wireframe.

### Fase 6: Otomasi 1 Gambar → v0.2 (± 1–2 minggu)
- [ ] `ml-worker/` dengan `uv`: wrapper `inference_psd.py` (mode full + head crop, seperti saran `parts`)
- [ ] Backend runner: (a) `gradio_client` ke HF Space, (b) script untuk cloud GPU (RunPod/Colab)
- [ ] Preprocess: hapus background, padding putih jadi persegi, buat head crop
- [ ] Merge hasil run full + run kepala (referensi: `refs/parts/src/assemble.ts`)
- [ ] Generate rongga mulut via inpainting (LaMa)
- [ ] CLI: `rigflow bake char.png -o char.inx`

**Selesai jika:** 1 perintah mengubah PNG → `.inx` yang bisa dipakai di Inochi Session.

### Fase 7: Kualitas Tinggi, Neural Teacher + ARAP → v0.3 (± 3–4 minggu, R&D)
- [ ] Teacher: Talking Head Anime 4 (repo demo MIT, **cek lisensi weights**) di ml-worker, render pose ekstrem (yaw ±, pitch ±, blink, mouth)
- [ ] Dense optical flow (RAFT) asli → teacher, per layer
- [ ] `rigflow-solve`: ARAP + least-squares (flow + landmark + regularisasi) dengan `faer`, paralel `rayon`
- [ ] Ganti keyform heuristik Head Yaw/Pitch dengan hasil fitting
- [ ] `rigflow-qa`: render grid parameter, deteksi bolong, segitiga terbalik (signed area), kemiripan identitas
- [ ] Loop otomatis: QA gagal → kurangi amplitudo / densifikasi mesh / inpaint

**Selesai jika:** gerak kepala terlihat jelas lebih natural dibanding v0.1 (bandingkan GIF side-by-side) dan QA lulus untuk semua sample.

### Fase 8: Editor & Polish → v1.0 (berkelanjutan)
- [ ] Editor koreksi: geser landmark, edit mask/tag layer, atur amplitudo per parameter
- [ ] Renderer **wgpu** sendiri (porting logika `render/deform_stack.rs` + `vertex_buffers.rs`), lepas dari OpenGL
- [ ] Build WASM + WebGPU → demo web
- [ ] Dokumentasi user + contoh karakter berlisensi bebas
- [ ] Rilis open-source (pilih lisensi, lihat bagian 12)

---

## 10. Strategi Testing

| Level | Apa | Alat |
|---|---|---|
| Unit | Kontur, CDT, split L/R, interpolasi keyform | `cargo test` |
| Golden/snapshot | Output `bundle.json`, jumlah vertex, render PNG dibanding referensi | `insta` crate + diff gambar |
| Round-trip | Export `.inx` → `parse_inp` → struktur sama | `cargo test` |
| Visual | Render grid parameter → contact sheet / GIF | `rigflow-qa` |
| Manual | Buka di Inochi Session + tracking webcam | checklist per rilis |

**Sample set:** simpan 5+ karakter uji di `samples/`. Gunakan **gambar buatan sendiri/AI yang kamu generate**, atau karakter dengan lisensi jelas. Gambar yang lisensinya tidak jelas taruh di `samples/private/` (gitignored).

---

## 11. Risiko & Mitigasi

| Risiko | Dampak | Mitigasi |
|---|---|---|
| See-through butuh CUDA, tidak jalan di Mac | Fase 6 tersendat | HF Space/ModelScope untuk sample, cloud GPU untuk otomasi. Fase 0–5 tidak bergantung padanya (pakai PSD) |
| inox2d masih prototype, spek Inochi2D bisa berubah | Export tidak terbaca Inochi Session | Validasi di **dua** tempat (inox2d + Inochi Session) sejak Fase 3, pin versi |
| Layer mulut/mata kurang lengkap | Kedip/mulut jelek | Generate rongga mulut, squash kelopak, inpainting |
| Gerak kepala heuristik terlihat flat | Kualitas v0.1 terbatas | Terima untuk MVP, perbaiki di Fase 7 |
| Lisensi weights model (THA4, LivePortrait) | Tidak bisa komersial | Cek lisensi sebelum integrasi, jadikan teacher opsional/pluggable |
| OpenGL deprecated di macOS | Preview suatu saat rusak | Migrasi ke wgpu di Fase 8 |
| Scope creep | Proyek tidak selesai | Patuhi non-goal, selesaikan MVP v0.1 dulu |

---

## 12. Lisensi & Credit

| Komponen | Lisensi | Cara pakai di Rigflow |
|---|---|---|
| inox2d | BSD-2-Clause | Dependensi Rust, **cantumkan LICENSE** |
| See-through (kode) | Apache-2.0 | Dijalankan terpisah di ml-worker, tidak di-vendor. Cek lisensi weights di Hugging Face |
| rig-c/parts | MIT | Referensi algoritma. Kalau ada potongan kode yang diport, cantumkan credit |
| wgpu, ort, spade, egui, candle | Apache-2.0 / MIT | Dependensi biasa |
| faer | MIT | Dependensi biasa |
| Talking Head Anime 4 demo | MIT (kode demo) | Repo inti tanpa lisensi, **jangan copy kode inti**. Cek lisensi weights |

**Lisensi Rigflow sendiri:** saran **MIT atau Apache-2.0** (kompatibel dengan semua dependensi di atas). Putuskan sebelum rilis publik.

Buat file `THIRD_PARTY_NOTICES.md` begitu mulai memakai dependensi.

---

## 13. Peta Referensi di `refs/`

| Kebutuhan | File referensi |
|---|---|
| Struktur model & node Inochi2D | `refs/inox2d/inox2d/src/puppet.rs`, `node.rs`, `node/components.rs` |
| Skema `payload.json` | `refs/inox2d/inox2d/src/formats/payload.rs` |
| Writer `.inp`/`.inx` | `refs/inox2d/inox2d/src/formats/inp.rs` (`dump_to_inp`) |
| Parameter & interpolasi keyform | `refs/inox2d/inox2d/src/params.rs`, `math/interp.rs`, `math/deform.rs` |
| Deform stack & render | `refs/inox2d/inox2d/src/render/deform_stack.rs`, `render/vertex_buffers.rs` |
| Physics pendulum | `refs/inox2d/inox2d/src/physics/pendulum/*.rs` |
| Renderer OpenGL | `refs/inox2d/inox2d-opengl/src/lib.rs` |
| Daftar tag layer | `refs/see-through/common/live2d/scrap_model.py` |
| Pipeline utama See-through | `refs/see-through/inference/scripts/inference_psd.py` |
| Split kiri/kanan & depth | `refs/see-through/inference/scripts/heuristic_partseg.py` |
| Inpainting | `refs/see-through/inference/scripts/infer_lama.py` |
| Merge run full + kepala | `refs/parts/src/assemble.ts`, `assembly-reading.ts` |
| Auto-mesh & kontur | `refs/parts/src/automesh.ts`, `contour.ts`, `explicitmesh.ts` |
| Depth & seam | `refs/parts/src/depthmaps.ts`, `boundarydepth.ts`, `behindseams.ts` |
| Syarat gambar input | `refs/parts/docs/PAINTING.md` |
| Cara cek kualitas | `refs/parts/docs/CHECKS.md` |

---

## 14. Pertanyaan Terbuka

- [ ] **Framing**: fokus setengah badan (disarankan) atau juga dukung full-body?
- [ ] **Tracking**: cukup andalkan Inochi Session, atau perlu tracker bawaan Rigflow?
- [ ] **Target distribusi**: aplikasi desktop, CLI saja, atau web?
- [ ] **Lisensi Rigflow**: MIT atau Apache-2.0?
- [ ] **GPU cloud**: perlu dianggarkan untuk Fase 6–7?
- [ ] **Nama parameter final**: ikut konvensi Inochi Session (verifikasi Fase 0)

---

## 15. Langkah Berikutnya

1. Jawab pertanyaan terbuka yang krusial (framing & tracking).
2. Mulai **Fase 0**: init git + workspace, jalankan inox2d dengan model contoh.
3. Generate 3 sample PSD lewat HF Space See-through.
4. Tulis `docs/inochi2d-format.md` dari hasil membaca `payload.rs`.

---

*Terakhir diperbarui: 13 Desember 2026*
