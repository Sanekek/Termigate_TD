const boldBit = 1 << 21;

export function installFramebuffer(term) {
  // xterm 6 has no public renderer registration API. Keep that integration
  // here so the existing fit and input APIs keep working.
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
    this.gl = this.canvas.getContext('webgl2', { alpha: false, depth: false, antialias: false });
    this.overlay = document.createElement('canvas');
    this.text = this.overlay.getContext('2d');
    if (!this.gl || !this.text) throw new Error('Could not create the framebuffer canvas');
    this.previousGlyphs = new Map();
    this.nextGlyphs = new Map();

    this.texture = this.gl.createTexture();
    this.framebuffer = this.gl.createFramebuffer();
    if (!this.texture || !this.framebuffer) throw new Error('Could not allocate the framebuffer');
    this.gl.bindTexture(this.gl.TEXTURE_2D, this.texture);
    this.gl.bindFramebuffer(this.gl.READ_FRAMEBUFFER, this.framebuffer);
    this.gl.framebufferTexture2D(
      this.gl.READ_FRAMEBUFFER, this.gl.COLOR_ATTACHMENT0, this.gl.TEXTURE_2D, this.texture, 0,
    );

    this.handleResize(term.cols, term.rows);
    this.canvas.className = 'termigate-layer';
    this.overlay.className = 'termigate-layer termigate-overlay';
    for (const layer of [this.canvas, this.overlay]) layer.setAttribute('aria-hidden', 'true');
    screen.append(this.canvas, this.overlay);
  }

  dispose() {
    this.gl.deleteFramebuffer(this.framebuffer);
    this.gl.deleteTexture(this.texture);
    this.canvas.remove();
    this.overlay.remove();
  }

  // The game hides the terminal cursor and draws its own focus and selection.
  onRequestRedraw() { return { dispose() {} }; }
  handleCursorMove() {}
  handleSelectionChanged() {}
  handleFocus() {}
  handleBlur() {}
  clear() {}
  // Only the optional screen reader buffer uses xterm's render notifications.
  renderRows() {}

  handleDevicePixelRatioChange() {
    this.handleResize(this.term.cols, this.term.rows);
  }

  handleCharSizeChanged() {
    this.handleDevicePixelRatioChange();
  }

  handleResize(cols, rows) {
    const dpr = window.devicePixelRatio;
    const width = Math.max(1, Math.floor(this.charSize.width * dpr));
    // Each terminal cell stacks two square game pixels.
    const height = 2 * width;
    if (this.dimensions && dpr === this.dpr && cols === this.cols && rows === this.rows &&
        width === this.dimensions.device.cell.width) return;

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
    this.dirtyRows = new Uint8Array(rows);
    this.previousGlyphs.clear();
    const { gl } = this;
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, cols, rows * 2, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);

    // The game layer stays at logical resolution until the compositor scales it.
    this.canvas.width = cols;
    this.canvas.height = rows * 2;
    this.overlay.width = deviceCanvas.width;
    this.overlay.height = deviceCanvas.height;
    for (const layer of [this.canvas, this.overlay]) {
      layer.style.width = `${cssCanvas.width}px`;
      layer.style.height = `${cssCanvas.height}px`;
    }
    this.screen.style.width = `${cssCanvas.width}px`;
    this.screen.style.height = `${cssCanvas.height}px`;

    const { fontSize, fontFamily } = this.term.options;
    const baseCellWidth = Math.max(1, Math.floor(this.charSize.width));
    const deviceFontSize = fontSize * width / baseCellWidth;
    this.regularFont = `400 ${deviceFontSize}px ${fontFamily}`;
    this.boldFont = `700 ${deviceFontSize}px ${fontFamily}`;
    this.text.font = this.regularFont;
    const metrics = this.text.measureText('M');
    // Fall back to typical font proportions when a browser exposes neither
    // bounding-box metric, so the baseline never becomes NaN.
    const ascent = metrics.fontBoundingBoxAscent ?? metrics.actualBoundingBoxAscent ?? deviceFontSize * 0.8;
    const descent = metrics.fontBoundingBoxDescent ?? metrics.actualBoundingBoxDescent ?? deviceFontSize * 0.2;
    this.baseline = Math.round((height + ascent - descent) / 2);
  }

  draw(pixels, glyphs) {
    const { cols, rows, gl } = this;
    // Ladybird drops the read-framebuffer binding when the canvas drawing
    // buffer is resized, so re-bind every frame instead of trusting the
    // binding made in the constructor.
    gl.bindTexture(gl.TEXTURE_2D, this.texture);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.framebuffer);
    gl.texSubImage2D(
      gl.TEXTURE_2D, 0, 0, 0, cols, rows * 2, gl.RGBA, gl.UNSIGNED_BYTE, pixels,
    );
    // The framebuffer starts at the top of the screen. Flip it for WebGL.
    gl.blitFramebuffer(0, 0, cols, rows * 2, 0, rows * 2, cols, 0, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    this.drawText(glyphs);
  }

  drawText(glyphs) {
    const { cols, text, dirtyRows, previousGlyphs, nextGlyphs } = this;
    const { width, height } = this.dimensions.device.cell;
    let changed = false;
    dirtyRows.fill(0);
    for (let i = 0; i < glyphs.length; i += 3) {
      const index = glyphs[i];
      // The 22 bits of glyph and style plus 24 bits of RGB fit exactly in a Number.
      const key = glyphs[i + 1] * 0x1000000 + glyphs[i + 2];
      nextGlyphs.set(index, key);
      if (previousGlyphs.get(index) !== key) {
        dirtyRows[Math.floor(index / cols)] = 1;
        changed = true;
      }
    }
    for (const index of previousGlyphs.keys()) {
      if (!nextGlyphs.has(index)) {
        dirtyRows[Math.floor(index / cols)] = 1;
        changed = true;
      }
    }
    previousGlyphs.clear();
    this.previousGlyphs = nextGlyphs;
    this.nextGlyphs = previousGlyphs;
    if (!changed) return;

    for (let row = 0; row < dirtyRows.length; row++) {
      if (dirtyRows[row]) text.clearRect(0, row * height, this.overlay.width, height);
    }
    for (let i = 0; i < glyphs.length; i += 3) {
      const index = glyphs[i];
      const row = Math.floor(index / cols);
      if (!dirtyRows[row]) continue;
      const glyph = glyphs[i + 1];
      text.font = (glyph & boldBit) ? this.boldFont : this.regularFont;
      text.fillStyle = '#' + glyphs[i + 2].toString(16).padStart(6, '0');
      text.fillText(String.fromCodePoint(glyph & (boldBit - 1)), (index % cols) * width,
        row * height + this.baseline, width);
    }
  }
}
