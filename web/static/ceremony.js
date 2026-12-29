// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

import { Call, Verdict, Verification } from "./rsk_emu.js";

export function copy(o, current) {
  switch (o.verdict) {
    case Verdict.Created: {
      const c = o.created();
      return {
        created: {
          id: c.id,
          authData: c.auth_data,
          algorithm: c.algorithm,
          publicKey: c.public_key,
          attestationObject: o.attestation_object(current.attested),
        },
      };
    }
    case Verdict.Asserted:
      return {
        assertions: Array.from({ length: o.count }, (_, i) => {
          const a = o.assertion(i);
          return {
            id: a.credential,
            authData: a.auth_data,
            signature: a.signature,
            user: a.user,
            userName: a.user_name,
          };
        }),
      };
    case Verdict.Status:
      return { status: o.status };
    case Verdict.NoVerification:
      return { noVerification: true };
    case Verdict.TooLarge:
      return { tooLarge: true };
    default:
      return { lost: o.message };
  }
}

export function request(current) {
  const { hash, rpId, credentials, verification } = current;
  const verify = Verification[verification];
  let call;
  if (current.create) {
    const { rpName, user, algorithms, discoverable } = current.create;
    call = Call.create(
      hash,
      rpId,
      rpName,
      user.id,
      user.name,
      user.displayName,
      new Int32Array(algorithms),
      discoverable,
      verify,
    );
  } else {
    call = Call.get(hash, rpId, verify);
  }
  for (const id of credentials) call.list(id);
  return call;
}
