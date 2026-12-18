"""A missing recipe must fail the full comparison before any models are compared."""

from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

from tools.compare_assets import check_coverage


class ComparisonCoverageTests(TestCase):
    def test_missing_reference_and_missing_export(self):
        with TemporaryDirectory() as folder:
            output = Path(folder)
            with self.assertRaisesRegex(ValueError, "no asset packages"):
                check_coverage(output, set())
            (output / "barrel.materials.zip").touch()
            check_coverage(output, {"barrel"})
            with self.assertRaisesRegex(ValueError, "Missing Rust exports: siumai"):
                check_coverage(output, {"barrel", "siumai"})
            (output / "siumai.materials.zip").touch()
            with self.assertRaisesRegex(ValueError, "Missing Python reference recipes: siumai"):
                check_coverage(output, {"barrel"})
