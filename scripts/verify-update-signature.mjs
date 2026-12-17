// Checks that an update's signature verifies with the public key the app trusts.
// Usage: node scripts/verify-update-signature.mjs <public key> <file> <signature file>
// Both keys and signatures are Tauri's base64 of a minisign file. Tauri only
// warns when it signs with a key that does not match the app's public key, and
// every installed copy would then refuse the update, so a release checks here.
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync } from "node:fs";

const [publicKey, file, signatureFile] = process.argv.slice(2);

if (!publicKey || !file || !signatureFile)
  throw new Error(
    "Usage: node scripts/verify-update-signature.mjs <public key> <file> <signature file>",
  );

// Tauri writes each minisign file as base64. Its second line is the base64 payload.
const minisignLines = (base64) =>
  Buffer.from(base64.trim(), "base64").toString("utf8").split("\n");
const keyId = (bytes) =>
  Buffer.from(bytes).reverse().toString("hex").toUpperCase();

const key = Buffer.from(minisignLines(publicKey)[1], "base64");
const [, signatureLine, trustedLine, globalLine] = minisignLines(
  readFileSync(signatureFile, "utf8"),
);
const signature = Buffer.from(signatureLine, "base64");
const trustedComment = trustedLine.replace(/^trusted comment: /, "");

const fail = (message) => {
  console.error(`::error::${message}`);
  process.exit(1);
};

if (key.length !== 42 || key.subarray(0, 2).toString() !== "Ed")
  fail("The public key is not a minisign Ed25519 key.");
if (signature.length !== 74)
  fail(`${signatureFile} is not a minisign signature.`);
if (!key.subarray(2, 10).equals(signature.subarray(2, 10)))
  fail(
    `${file} is signed with key ${keyId(signature.subarray(2, 10))}, but the app trusts key ${keyId(key.subarray(2, 10))}. Check the TAURI_SIGNING_PRIVATE_KEY secret.`,
  );

const ed25519 = createPublicKey({
  key: {
    kty: "OKP",
    crv: "Ed25519",
    x: key.subarray(10).toString("base64url"),
  },
  format: "jwk",
});

// `ED` signs the BLAKE2b-512 hash of the file, the legacy `Ed` the file itself.
const algorithm = signature.subarray(0, 2).toString();
const content = readFileSync(file);
const signed =
  algorithm === "ED"
    ? createHash("blake2b512").update(content).digest()
    : algorithm === "Ed"
      ? content
      : fail(`${signatureFile} uses an unknown algorithm, ${algorithm}.`);

if (!verify(null, signed, ed25519, signature.subarray(10)))
  fail(`The signature of ${file} does not verify with the app's public key.`);

// The global signature covers the signature and its trusted comment.
const global = Buffer.concat([
  signature.subarray(10),
  Buffer.from(trustedComment),
]);

if (!verify(null, global, ed25519, Buffer.from(globalLine, "base64")))
  fail(`The trusted comment of ${signatureFile} does not verify.`);

console.log(
  `${file} is signed with key ${keyId(key.subarray(2, 10))}, which the app trusts.`,
);
