(() => {
  const origin = "https://ce-file-tools.vercel.app";
  if (location.origin !== origin || window.__ceFileDrop) {
    return;
  }
  window.__ceFileDrop = true;

  const messageType = "ce-desktop-tools:file-drop";
  const readyType = "ce-desktop-tools:file-drop-ready";
  const resultType = "ce-desktop-tools:file-drop-result";
  let parentOrigin = "*";
  let host = null;
  let active = null;
  let stamp = 1;
  const byFile = new WeakMap();
  const empty = new DataTransfer();
  const originalEntry = DataTransferItem.prototype.webkitGetAsEntry;

  DataTransferItem.prototype.webkitGetAsEntry = function webkitGetAsEntry() {
    try {
      const file = this.getAsFile();
      if (file && byFile.has(file)) {
        return byFile.get(file);
      }
      if (file && active) {
        const hit = active.get(fileKey(file));
        if (hit) {
          return hit;
        }
      }
    } catch {
      // Fall through to the browser's own entry.
    }
    return originalEntry ? originalEntry.call(this) : null;
  };

  window.parent.postMessage({ type: readyType }, "*");

  window.addEventListener("message", (event) => {
    if (event.source !== window.parent || !event.data || event.data.type !== messageType) {
      return;
    }
    if (event.origin && event.origin !== "null") {
      parentOrigin = event.origin;
    }
    const point = event.data;
    if (point.phase === "ping") {
      window.parent.postMessage({ type: readyType }, parentOrigin === "*" ? "*" : parentOrigin);
      return;
    }
    if (point.phase === "leave") {
      leave();
      return;
    }
    if (point.phase === "over") {
      hover(point.x, point.y);
      return;
    }
    if (point.phase === "drop") {
      deliver(point.x, point.y, point.files);
    }
  });

  function hover(x, y) {
    const next = findHost(x, y);
    if (host && host.el !== next?.el) {
      call(host.props, "onDragLeave", empty);
      host = null;
    }
    if (!next) {
      return;
    }
    if (!host) {
      call(next.props, "onDragEnter", empty);
      host = next;
    }
    call(next.props, "onDragOver", empty);
  }

  function leave() {
    if (!host) {
      return;
    }
    call(host.props, "onDragLeave", empty);
    host = null;
  }

  function deliver(x, y, files) {
    const next = findHost(x, y) || host;
    leave();
    if (!next) {
      reply(false, "Drop the files on a tool.");
      return;
    }
    const built = buildTransfer(files);
    if (!built) {
      reply(false, "No files were found in that drop.");
      return;
    }
    active = built.keys;
    try {
      call(next.props, "onDrop", built.transfer);
      reply(true);
    } catch (error) {
      reply(false, error instanceof Error ? error.message : "That drop could not be opened.");
    } finally {
      active = null;
    }
  }

  function reply(ok, message) {
    window.parent.postMessage({ type: resultType, ok, message: message || "" }, parentOrigin);
  }

  function findHost(x, y) {
    let el = document.elementFromPoint(x, y);
    while (el) {
      const props = reactProps(el);
      if (props && typeof props.onDrop === "function") {
        return { el, props };
      }
      el = el.parentElement;
    }
    return null;
  }

  function reactProps(el) {
    for (const key of Object.keys(el)) {
      if (key.startsWith("__reactProps$") || key.startsWith("__reactEventHandlers$")) {
        return el[key];
      }
    }
    for (const key of Object.keys(el)) {
      if (key.startsWith("__reactFiber$") || key.startsWith("__reactInternalInstance$")) {
        return el[key]?.memoizedProps ?? null;
      }
    }
    return null;
  }

  function call(props, name, transfer) {
    const handler = props[name];
    if (typeof handler !== "function") {
      return;
    }
    handler({
      type: name === "onDrop" ? "drop" : name === "onDragEnter" ? "dragenter" : name === "onDragOver" ? "dragover" : "dragleave",
      preventDefault() {},
      stopPropagation() {},
      persist() {},
      dataTransfer: transfer,
    });
  }

  function buildTransfer(files) {
    if (!Array.isArray(files) || files.length === 0) {
      return null;
    }
    const roots = [];
    for (const piece of files) {
      if (!piece || typeof piece.name !== "string" || typeof piece.relativePath !== "string" || !(piece.buffer instanceof ArrayBuffer)) {
        continue;
      }
      const parts = piece.relativePath.split("/").filter(Boolean);
      if (parts.length === 0) {
        continue;
      }
      const file = new File([piece.buffer], piece.name, { type: piece.type || "", lastModified: stamp++ });
      if (parts.length === 1) {
        roots.push({ kind: "file", name: piece.name, file });
        continue;
      }
      let dir = roots.find((root) => root.kind === "dir" && root.name === parts[0]);
      if (!dir) {
        dir = { kind: "dir", name: parts[0], children: new Map() };
        roots.push(dir);
      }
      let cursor = dir;
      for (let index = 1; index < parts.length - 1; index += 1) {
        let next = cursor.children.get(parts[index]);
        if (!next || next.kind !== "dir") {
          next = { kind: "dir", name: parts[index], children: new Map() };
          cursor.children.set(parts[index], next);
        }
        cursor = next;
      }
      cursor.children.set(parts[parts.length - 1], { kind: "file", name: piece.name, file });
    }
    if (roots.length === 0) {
      return null;
    }
    const transfer = new DataTransfer();
    const keys = new Map();
    for (const root of roots) {
      const entry = toEntry(root);
      const item = root.kind === "file" ? root.file : new File([], root.name, { type: "application/x-directory", lastModified: stamp++ });
      transfer.items.add(item);
      byFile.set(item, entry);
      keys.set(fileKey(item), entry);
    }
    return { transfer, keys };
  }

  function toEntry(node) {
    if (node.kind === "file") {
      return fileEntry(node.file);
    }
    return dirEntry(node.name, [...node.children.values()].map(toEntry));
  }

  function fileEntry(file) {
    return {
      isFile: true,
      isDirectory: false,
      name: file.name,
      file(ok, err) {
        try {
          ok(file);
        } catch (error) {
          if (err) {
            err(error);
          }
        }
      },
    };
  }

  function dirEntry(name, children) {
    return {
      isFile: false,
      isDirectory: true,
      name,
      createReader() {
        let sent = false;
        return {
          readEntries(ok, err) {
            try {
              if (sent) {
                ok([]);
                return;
              }
              sent = true;
              ok(children);
            } catch (error) {
              if (err) {
                err(error);
              }
            }
          },
        };
      },
    };
  }

  function fileKey(file) {
    return `${file.name}\0${file.size}\0${file.lastModified}`;
  }
})();
