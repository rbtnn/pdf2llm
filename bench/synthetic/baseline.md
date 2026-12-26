# Synthetic PDF layout benchmark

| Split | Docs | Overall | NID | Table cell F1 | Table det P/R | Heading P/R/F1 | Number P/R |
|---|---:|---:|---:|---:|---:|---:|---:|
| dev | 810 | 0.9870 | 0.9812 | 0.9799 | 0.9902/0.9595 | 1.0000/1.0000/1.0000 | 1.0000/1.0000 |
| validation | 270 | 0.9851 | 0.9804 | 0.9750 | 0.9632/0.9357 | 1.0000/1.0000/1.0000 | 0.9995/1.0000 |
| holdout | 270 | 0.9833 | 0.9823 | 0.9677 | 0.9630/0.9286 | 1.0000/1.0000/1.0000 | 0.9996/1.0000 |

| Split | Category | Docs | Overall | NID | Table F1 | Heading F1 |
|---|---|---:|---:|---:|---:|---:|
| dev | borderless_multiline | 60 | 0.8811 | 0.8812 | 0.7622 | 1.0000 |
| dev | borderless_table | 60 | 0.9798 | 0.9727 | 0.9667 | 1.0000 |
| dev | columns | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | empty_cells | 60 | 0.9914 | 0.9743 | 1.0000 | 1.0000 |
| dev | hard_headings | 60 | 0.9997 | 0.9990 | 1.0000 | 1.0000 |
| dev | hard_negative_heading | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | headings | 90 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | japanese | 60 | 0.9831 | 0.9493 | 1.0000 | 1.0000 |
| dev | multiline_cells | 60 | 0.9968 | 0.9905 | 1.0000 | 1.0000 |
| dev | negative_heading | 60 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| dev | negative_table | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | ruled_table | 60 | 0.9938 | 0.9813 | 1.0000 | 1.0000 |
| dev | span_cells | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | borderless_multiline | 20 | 0.8399 | 0.8574 | 0.6623 | 1.0000 |
| validation | borderless_table | 20 | 0.9938 | 0.9814 | 1.0000 | 1.0000 |
| validation | columns | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | empty_cells | 20 | 0.9926 | 0.9778 | 1.0000 | 1.0000 |
| validation | hard_headings | 20 | 0.9997 | 0.9990 | 1.0000 | 1.0000 |
| validation | hard_negative_heading | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | headings | 30 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | japanese | 20 | 0.9833 | 0.9498 | 1.0000 | 1.0000 |
| validation | multiline_cells | 20 | 0.9968 | 0.9905 | 1.0000 | 1.0000 |
| validation | negative_heading | 20 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| validation | negative_table | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | ruled_table | 20 | 0.9938 | 0.9813 | 1.0000 | 1.0000 |
| validation | span_cells | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | borderless_multiline | 20 | 0.8576 | 0.9092 | 0.6638 | 1.0000 |
| holdout | borderless_table | 20 | 0.9528 | 0.9585 | 0.9000 | 1.0000 |
| holdout | columns | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | empty_cells | 20 | 0.9922 | 0.9767 | 1.0000 | 1.0000 |
| holdout | hard_headings | 20 | 0.9997 | 0.9990 | 1.0000 | 1.0000 |
| holdout | hard_negative_heading | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | headings | 30 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | japanese | 20 | 0.9833 | 0.9500 | 1.0000 | 1.0000 |
| holdout | multiline_cells | 20 | 0.9967 | 0.9900 | 1.0000 | 1.0000 |
| holdout | negative_heading | 20 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| holdout | negative_table | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | ruled_table | 20 | 0.9935 | 0.9804 | 1.0000 | 1.0000 |
| holdout | span_cells | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
