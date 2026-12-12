# SPDX-License-Identifier: AGPL-3.0-or-later
"""Compare the ABI declared by a consumer with the descriptor Plugify loads."""

from abi_signatures import first_mismatch, signature


def check_abi(provider, consumer):
    if provider["name"] != consumer["name"]:
        raise ValueError(f"Expected {consumer['name']}, got {provider['name']}")

    if mismatch := first_mismatch(provider, consumer):
        field, symbol, _ = mismatch
        raise ValueError(f"{provider['name']} ABI mismatch: {field} {symbol}")
