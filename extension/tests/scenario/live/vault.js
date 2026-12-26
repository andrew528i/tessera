"use strict";

const net = require("node:net");
const { Worker, isMainThread, workerData, receiveMessageOnPort, MessageChannel } = require("node:worker_threads");

const PATIENCE = 60000;

if (!isMainThread) {
  const { path, port, flag } = workerData;
  let socket = null;
  let buffer = "";
  const answer = (value) => {
    port.postMessage(value);
    Atomics.store(flag, 0, 1);
    Atomics.notify(flag, 0);
  };
  const failed = (error) => {
    socket?.destroy();
    socket = null;
    answer({ error: String(error) });
  };
  const connect = () => {
    buffer = "";
    socket = net.connect(path);
    socket.setEncoding("utf8");
    socket.on("data", (chunk) => {
      buffer += chunk;
      if (buffer.includes("\n")) {
        const line = buffer.slice(0, buffer.indexOf("\n"));
        buffer = buffer.slice(line.length + 1);
        answer(JSON.parse(line));
      }
    });
    socket.on("error", failed);
  };
  port.on("message", (request) => {
    if (!socket || request.fresh) {
      socket?.destroy();
      connect();
    }
    socket.write(`${JSON.stringify(request.ask)}\n`);
  });
}

function openVault(path) {
  const { port1, port2 } = new MessageChannel();
  const flag = new Int32Array(new SharedArrayBuffer(4));
  const worker = new Worker(__filename, { workerData: { path, port: port2, flag }, transferList: [port2] });
  worker.unref();
  return (ask, fresh = false) => {
    Atomics.store(flag, 0, 0);
    port1.postMessage({ ask, fresh });
    if (Atomics.wait(flag, 0, 0, PATIENCE) === "timed-out") {
      throw new Error(`the daemon never answered ${ask.op}`);
    }
    return receiveMessageOnPort(port1).message;
  };
}

module.exports = { openVault };
