"""Check that the public Pages site serves each file in the release zip."""
import sys
import time
from urllib.error import URLError
from urllib.parse import quote, urljoin
from urllib.request import urlopen
from zipfile import ZipFile

archive, base = sys.argv[1:]
with ZipFile(archive) as package:
    for attempt in range(6):
        try:
            for name in package.namelist():
                url = urljoin(base.rstrip("/") + "/", quote(name))
                with urlopen(url, timeout=15) as response:
                    if response.read() != package.read(name):
                        raise ValueError(f"Deployed bytes differ for {url}")
            break
        except (URLError, TimeoutError, ValueError) as error:
            if attempt == 5:
                raise
            print(f"Waiting for Pages to serve this release: {error}", file=sys.stderr)
            time.sleep(5)
