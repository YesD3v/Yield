# SPDX-FileCopyrightText: 2026 YesD3v
# SPDX-License-Identifier: LicenseRef-Yield-1.0
"""The app's icon out of the mark: white on black, with round corners. icon.py assets/yield.svg icon.svg"""
import re, sys

path = re.search(r'<path d="([^"]+)"', open(sys.argv[1], encoding='utf-8').read()).group(1)
# As on Windows: in the middle, a little over half as wide as the square.
k = 512 * 0.56 / 171.92
open(sys.argv[2], 'w', encoding='utf-8').write(f'''<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
  <rect width="512" height="512" rx="112" fill="#000"/>
  <path transform="translate(256 {256 + 15 * k:.2f}) scale({k:.4f})" d="{path}" fill="#fff"/>
</svg>
''')
