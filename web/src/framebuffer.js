const upperHalfBlock = 0x2580;
const defaultBackground = 0x101010;
const defaultForeground = 0xffffff;

export function installFramebuffer(term) {
  // xterm 6 has no public renderer registration API. Keep that integration
  // here so the existing fit, input, accessibility, and onRender APIs work.
  const { _renderService, _charSizeService, screenElement } = term._core;
  const renderer = new FramebufferRenderer(term, screenElement, _charSizeService);
  _renderService.setRenderer(renderer);
  return renderer;
}

class FramebufferRenderer {
  constructor(term, screen, charSize) {
    this.term = term;
    this.screen = screen;
    this.charSize = charSize;
    this.canvas = document.createElement('canvas');
    this.gl = this.canvas.getContext('webgl2', { depth: false, antialias: false });
    this.fontMetrics = document.createElement('canvas').getContext('2d');
    if (!this.gl || !this.fontMetrics) throw new Error('Could not create the framebuffer canvas');
    this.textLayers = new Map();

    this.texture = this.gl.createTexture();
    this.framebuffer = this.gl.createFramebuffer();
    if (!this.texture || !this.framebuffer) throw new Error('Could not allocate the framebuffer');
    this.gl.bindTexture(this.gl.TEXTURE_2D, this.texture);
    this.gl.bindFramebuffer(this.gl.READ_FRAMEBUFFER, this.framebuffer);
    this.gl.framebufferTexture2D(
      this.gl.READ_FRAMEBUFFER, this.gl.COLOR_ATTACHMENT0, this.gl.TEXTURE_2D, this.texture, 0,
    );

    this.cell = term.buffer.active.getNullCell();
    this.handleResize(term.cols, term.rows);
    this.canvas.className = 'termigate-layer';
    this.canvas.setAttribute('aria-hidden', 'true');
    screen.append(this.canvas);
  }

  dispose() {
    this.gl.deleteFramebuffer(this.framebuffer);
    this.gl.deleteTexture(this.texture);
    this.canvas.remove();
    this.clearTextLayers();
  }

  clearTextLayers() {
    for (const { canvas } of this.textLayers.values()) canvas.remove();
    this.textLayers.clear();
  }

  // The game hides the terminal cursor and draws its own focus and selection.
  onRequestRedraw() { return { dispose() {} }; }
  handleCursorMove() {}
  handleSelectionChanged() {}
  handleFocus() {}
  handleBlur() {}

  handleDevicePixelRatioChange() {
    return this.handleResize(this.term.cols, this.term.rows);
  }

  handleCharSizeChanged() {
    this.handleDevicePixelRatioChange();
  }

  handleResize(cols, rows) {
    const dpr = window.devicePixelRatio;
    const width = Math.max(1, Math.floor(this.charSize.width * dpr));
    // Each terminal cell contains two game pixels. Give both halves the same
    // integer number of device pixels, including at fractional browser zoom.
    const height = 2 * Math.max(1, Math.ceil(this.charSize.height * dpr / 2));
    const previousCell = this.dimensions?.device.cell;
    if (dpr === this.dpr && cols === this.cols && rows === this.rows &&
        width === previousCell.width && height === previousCell.height) return false;

    this.dpr = dpr;
    const deviceCell = { width, height };
    const deviceCanvas = { width: cols * width, height: rows * height };
    const cssCell = { width: width / dpr, height: height / dpr };
    const cssCanvas = { width: cols * cssCell.width, height: rows * cssCell.height };
    this.dimensions = {
      css: { cell: cssCell, canvas: cssCanvas },
      device: { cell: deviceCell, canvas: deviceCanvas, char: { ...deviceCell, left: 0, top: 0 } },
    };

    this.cols = cols;
    this.rows = rows;
    this.pixels = new Uint8Array(cols * rows * 2 * 4);
    this.colors = new DataView(this.pixels.buffer);
    this.textCells = new Array(cols * rows);
    const { gl } = this;
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, cols, rows * 2, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);

    // The game layer stays at logical resolution until the compositor scales it.
    this.canvas.width = cols;
    this.canvas.height = rows * 2;
    this.canvas.style.width = `${cssCanvas.width}px`;
    this.canvas.style.height = `${cssCanvas.height}px`;
    this.screen.style.width = `${cssCanvas.width}px`;
    this.screen.style.height = `${cssCanvas.height}px`;

    this.clearTextLayers();
    const { fontSize, fontFamily } = this.term.options;
    this.regularFont = `400 ${fontSize * dpr}px ${fontFamily}`;
    this.boldFont = `700 ${fontSize * dpr}px ${fontFamily}`;
    this.fontMetrics.font = this.regularFont;
    const metrics = this.fontMetrics.measureText('M');
    const ascent = metrics.fontBoundingBoxAscent ?? metrics.actualBoundingBoxAscent;
    const descent = metrics.fontBoundingBoxDescent ?? metrics.actualBoundingBoxDescent;
    this.baseline = Math.round((height + ascent - descent) / 2);
    this.clear();
    return true;
  }

  clear() {
    this.fullRedraw = true;
  }

  drawTextRow(row, size) {
    const { cols, dpr } = this;
    const glyphs = this.textCells.slice(row * cols, (row + 1) * cols);
    const first = glyphs.findIndex(Boolean);
    let layer = this.textLayers.get(row);
    if (first === -1) {
      layer?.canvas.remove();
      this.textLayers.delete(row);
      return;
    }
    const last = glyphs.findLastIndex(Boolean);
    const width = Math.min(cols - first, last - first + glyphs[last].width) * size.width;
    if (!layer) {
      const canvas = document.createElement('canvas');
      canvas.className = 'termigate-layer termigate-overlay';
      canvas.setAttribute('aria-hidden', 'true');
      canvas.height = size.height;
      canvas.style.top = `${row * size.height / dpr}px`;
      canvas.style.height = `${size.height / dpr}px`;
      layer = { canvas, text: canvas.getContext('2d') };
      this.textLayers.set(row, layer);
      this.screen.append(canvas);
    }
    const { canvas, text } = layer;
    if (canvas.width !== width) canvas.width = width;
    canvas.style.width = `${width / dpr}px`;
    canvas.style.left = `${first * size.width / dpr}px`;
    text.clearRect(0, 0, width, size.height);
    for (let col = first; col <= last; col++) {
      const glyph = glyphs[col];
      if (!glyph) continue;
      text.font = glyph.bold ? this.boldFont : this.regularFont;
      text.fillStyle = '#' + glyph.fg.toString(16).padStart(6, '0');
      text.fillText(glyph.chars, (col - first) * size.width, this.baseline, glyph.width * size.width);
    }
  }

  renderRows(start, end) {
    if (this.gl.isContextLost()) return;
    const { cols, rows, gl, cell, textCells } = this;
    if (this.fullRedraw) {
      start = 0;
      end = rows - 1;
      this.fullRedraw = false;
    }
    const active = this.term.buffer.active;

    // Screen.cur and Screen.tx arrive over the existing ANSI protocol. A
    // half block carries two framebuffer colors. Text cells carry the overlay.
    for (let row = start; row <= end; row++) {
      const line = active.getLine(active.viewportY + row);
      let textChanged = false;
      for (let col = 0; col < cols; col++) {
        const entry = line?.getCell(col, cell);
        const bg = entry?.isBgRGB() ? entry.getBgColor() : defaultBackground;
        const fg = entry?.isFgRGB() ? entry.getFgColor() : defaultForeground;
        const code = entry?.getCode();
        const halfBlock = code === upperHalfBlock;
        const offset = (row * 2 * cols + col) * 4;
        this.colors.setUint32(offset, ((halfBlock ? fg : bg) << 8) | 255);
        this.colors.setUint32(offset + cols * 4, (bg << 8) | 255);

        const index = row * cols + col;
        const previous = textCells[index];
        if (halfBlock || !code || code === 32) {
          if (previous) {
            textCells[index] = undefined;
            textChanged = true;
          }
          continue;
        }
        const chars = entry.getChars();
        const bold = entry.isBold();
        const width = entry.getWidth();
        if (previous?.chars === chars && previous.fg === fg &&
            previous.bold === bold && previous.width === width) continue;
        textCells[index] = { chars, fg, bold, width };
        textChanged = true;
      }
      if (textChanged) this.drawTextRow(row, this.dimensions.device.cell);
    }

    const rowBytes = cols * 2 * 4;
    gl.texSubImage2D(
      gl.TEXTURE_2D, 0, 0, start * 2, cols, (end - start + 1) * 2,
      gl.RGBA, gl.UNSIGNED_BYTE, this.pixels.subarray(start * rowBytes, (end + 1) * rowBytes),
    );
    // The terminal's row zero is the top of the screen. Flip the destination
    // rectangle and let CSS scale each game pixel to an integer device size.
    gl.blitFramebuffer(0, 0, cols, rows * 2, 0, rows * 2, cols, 0, gl.COLOR_BUFFER_BIT, gl.NEAREST);
  }
}
