/** A v4 UUID. `crypto.randomUUID` exists only in secure contexts, and a phone on an added address is plain http. */
export const newKey = (): string =>
  // Each 0, 1 or 8 becomes a random hex digit; 4 stays (version) and 8's top bits give the variant.
  "10000000-1000-4000-8000-100000000000".replace(/[018]/g, (c) =>
    (+c ^ (crypto.getRandomValues(new Uint8Array(1))[0] & (15 >> (+c / 4)))).toString(16),
  );
