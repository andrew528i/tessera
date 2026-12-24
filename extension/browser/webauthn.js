"use strict";

(() => {
  if (!globalThis.CredentialsContainer || !globalThis.PublicKeyCredential) {
    return;
  }
  const CHANNEL = "tessera-webauthn";
  const container = CredentialsContainer.prototype;
  const nativeGet = container.get;
  const nativeCreate = container.create;
  const nativeConditional = PublicKeyCredential.isConditionalMediationAvailable;
  const nativePlatform = PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable;
  const post = window.postMessage.bind(window);
  const origin = location.origin;
  const waiting = new Map();
  const ACK_MILLIS = 1500;
  const ERRORS = {
    not_allowed: ["NotAllowedError", "The operation either timed out or was not allowed."],
    invalid_state: ["InvalidStateError", "The authenticator already holds a passkey for this account."],
    not_supported: ["NotSupportedError", "The authenticator does not support the requested algorithms."],
    security: ["SecurityError", "The relying party ID is not a registrable domain suffix of, nor equal to the current domain."],
    data: ["DataError", "The request is not valid."],
    abort: ["AbortError", "The operation was aborted."],
  };

  addEventListener("message", (event) => {
    const message = event.data;
    if (event.source !== window || message?.channel !== CHANNEL || message.from !== "tessera") {
      return;
    }
    const pending = waiting.get(message.id);
    if (!pending) {
      return;
    }
    if (message.ack) {
      clearTimeout(pending.timer);
      return;
    }
    waiting.delete(message.id);
    clearTimeout(pending.timer);
    pending.resolve(message);
  });

  function ask(kind, request, mediation, signal) {
    return new Promise((resolve) => {
      const id = crypto.randomUUID();
      const timer = setTimeout(() => {
        if (waiting.delete(id)) {
          resolve({ fallback: true });
        }
      }, ACK_MILLIS);
      waiting.set(id, { resolve, timer });
      if (signal) {
        signal.addEventListener("abort", () => {
          const pending = waiting.get(id);
          if (pending) {
            waiting.delete(id);
            clearTimeout(pending.timer);
            post({ channel: CHANNEL, from: "page", id, kind: "abort" }, origin);
            resolve({ error: "abort" });
          }
        }, { once: true });
      }
      post({ channel: CHANNEL, from: "page", id, kind, request, mediation }, origin);
    });
  }

  function encode(buffer) {
    const bytes = buffer instanceof ArrayBuffer ? new Uint8Array(buffer) : new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength);
    let binary = "";
    for (const byte of bytes) {
      binary += String.fromCharCode(byte);
    }
    return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }

  function decode(text) {
    const binary = atob(text.replace(/-/g, "+").replace(/_/g, "/"));
    return Uint8Array.from(binary, (character) => character.charCodeAt(0)).buffer;
  }

  function plain(value) {
    if (value instanceof ArrayBuffer || ArrayBuffer.isView(value)) {
      return encode(value);
    }
    if (Array.isArray(value)) {
      return value.map(plain);
    }
    if (value && typeof value === "object") {
      return Object.fromEntries(Object.entries(value).filter(([name, item]) => name !== "extensions" && typeof item !== "function" && item !== undefined).map(([name, item]) => [name, plain(item)]));
    }
    return value;
  }

  function shaped(base, values, methods) {
    const read = Object.entries(values).map(([name, value]) => [name, { get: { [name]: () => value }[name], enumerable: true, configurable: true }]);
    const calls = Object.entries(methods).map(([name, value]) => [name, { value, writable: true, enumerable: true, configurable: true }]);
    return new Proxy(Object.create(Object.create(base, Object.fromEntries([...read, ...calls]))), {});
  }

  function credential(json, created) {
    const reply = json.response;
    const response = created
      ? shaped(
          AuthenticatorAttestationResponse.prototype,
          { clientDataJSON: decode(reply.clientDataJSON), attestationObject: decode(reply.attestationObject) },
          {
            getTransports: () => [...reply.transports],
            getAuthenticatorData: () => decode(reply.authenticatorData),
            getPublicKey: () => decode(reply.publicKey),
            getPublicKeyAlgorithm: () => reply.publicKeyAlgorithm,
          },
        )
      : shaped(AuthenticatorAssertionResponse.prototype, {
          clientDataJSON: decode(reply.clientDataJSON),
          authenticatorData: decode(reply.authenticatorData),
          signature: decode(reply.signature),
          userHandle: reply.userHandle ? decode(reply.userHandle) : null,
        }, {});
    return shaped(
      PublicKeyCredential.prototype,
      { id: json.id, rawId: decode(json.rawId), type: json.type, authenticatorAttachment: json.authenticatorAttachment, response },
      { getClientExtensionResults: () => structuredClone(json.clientExtensionResults ?? {}), toJSON: () => structuredClone(json) },
    );
  }

  function failure(code) {
    const [name, message] = ERRORS[code] ?? ERRORS.not_allowed;
    return new DOMException(message, name);
  }

  async function handled(kind, options, native, self) {
    const signal = options?.signal;
    if (signal?.aborted) {
      throw failure("abort");
    }
    let request;
    try {
      request = JSON.stringify(plain(options.publicKey));
    } catch {
      return native.call(self, options);
    }
    const mediation = options.mediation ?? "optional";
    if (mediation === "silent") {
      return native.call(self, options);
    }
    const answer = await ask(kind, request, mediation, signal);
    if (answer.fallback) {
      return native.call(self, options);
    }
    if (answer.error) {
      throw failure(answer.error);
    }
    return credential(JSON.parse(answer.credential), kind === "create");
  }

  function replace(target, name, value) {
    Object.defineProperty(target, name, { value, writable: true, configurable: true, enumerable: false });
  }

  replace(container, "get", {
    get(options) {
      return options?.publicKey ? handled("get", options, nativeGet, this) : nativeGet.call(this, options);
    },
  }.get);
  replace(container, "create", {
    create(options) {
      return options?.publicKey ? handled("create", options, nativeCreate, this) : nativeCreate.call(this, options);
    },
  }.create);
  const available = (native) => async () => {
    const answer = await ask("available", "{}", "silent");
    return answer.available === true || (native ? native.call(PublicKeyCredential) : false);
  };
  replace(PublicKeyCredential, "isConditionalMediationAvailable", available(nativeConditional));
  replace(PublicKeyCredential, "isUserVerifyingPlatformAuthenticatorAvailable", available(nativePlatform));
})();
