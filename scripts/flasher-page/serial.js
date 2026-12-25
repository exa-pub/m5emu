// Web Serial in front of m5emu: `navigator.serial` with the emulator's serial ports, for a page that
// flashes boards. A port is the WebSocket `GET /api/serial` (api/openapi.yaml): bytes both ways, the
// baud rate, DTR and RTS. Load it before the page's own scripts, with
//
//   window.m5emuSerial = { ports: [{ url: 'ws://host/api/serial?port=usb', vid: 0x1a86, pid: 0x55d4 }] };
//
// The port chooser is not shown: `requestPort` gives the first port that the filters admit.
// Not modelled: a native USB port that disappears while its chip resets (the emulator keeps it), and
// bytes lost when the page does not read.
(() => {
  const error = (name, message) => new DOMException(message, name);

  class Port extends EventTarget {
    #at; #socket = null; #lines = { dtr: false, rts: false }; #input = null; #readable = null; #writable = null;
    constructor(at) { super(); this.#at = at; }

    getInfo() { return this.#at.vid === undefined ? {} : { usbVendorId: this.#at.vid, usbProductId: this.#at.pid }; }

    async open({ baudRate }) {
      if (this.#socket) throw error('InvalidStateError', 'The port is already open.');
      const socket = new WebSocket(this.#at.url);
      socket.binaryType = 'arraybuffer';
      this.#socket = socket;
      await new Promise((resolve, reject) => {
        socket.onopen = resolve;
        socket.onerror = () => { this.#socket = null; reject(error('NetworkError', 'Failed to open serial port.')); };
      });
      socket.onmessage = (m) => { if (this.#input) this.#input.enqueue(new Uint8Array(m.data)); };
      socket.onclose = () => { if (this.#socket === socket) this.#end(error('NetworkError', 'The device has been lost.')); };
      // the host raises both lines when it opens a port
      this.#lines = { dtr: true, rts: true };
      socket.send(JSON.stringify({ baud: baudRate, ...this.#lines }));
      this.#writable = new WritableStream({
        write: (chunk) => {
          if (this.#socket !== socket) throw error('NetworkError', 'The device has been lost.');
          socket.send(chunk);
        },
      });
    }

    get readable() {
      if (this.#socket && !this.#readable) {
        this.#readable = new ReadableStream({
          start: (c) => { this.#input = c; },
          cancel: () => { this.#input = null; this.#readable = null; },
        });
      }
      return this.#readable;
    }

    get writable() { return this.#writable; }

    async setSignals({ dataTerminalReady, requestToSend }) {
      if (!this.#socket) throw error('InvalidStateError', 'The port is closed.');
      if (dataTerminalReady !== undefined) this.#lines.dtr = !!dataTerminalReady;
      if (requestToSend !== undefined) this.#lines.rts = !!requestToSend;
      this.#socket.send(JSON.stringify(this.#lines));
    }

    async getSignals() { return { dataCarrierDetect: false, clearToSend: false, ringIndicator: false, dataSetReady: false }; }

    async close() {
      if (!this.#socket) throw error('InvalidStateError', 'The port is already closed.');
      const socket = this.#socket;
      const closed = new Promise((r) => socket.addEventListener('close', r));
      this.#end(null);
      socket.close();
      await closed;
    }

    async forget() {}

    #end(why) {
      const input = this.#input;
      this.#socket = this.#input = this.#readable = this.#writable = null;
      if (input) try { if (why) input.error(why); else input.close(); } catch { /* cancelled */ }
    }
  }

  class Serial extends EventTarget {
    #ports = window.m5emuSerial.ports.map((p) => new Port(p));
    async getPorts() { return [...this.#ports]; }
    async requestPort({ filters = [] } = {}) {
      const fits = (i, f) => i.usbVendorId === f.usbVendorId && (f.usbProductId === undefined || i.usbProductId === f.usbProductId);
      const port = this.#ports.find((p) => !filters.length || filters.some((f) => fits(p.getInfo(), f)));
      if (!port) throw error('NotFoundError', 'No port selected by the user.');
      return port;
    }
  }

  Object.defineProperty(navigator, 'serial', { configurable: true, value: new Serial() });
})();
