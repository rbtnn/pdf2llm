# Synthetic PDF layout benchmark

| Split | Docs | Overall | NID | Table cell F1 | Table det P/R | Heading P/R/F1 | Number P/R |
|---|---:|---:|---:|---:|---:|---:|---:|
| dev | 630 | 0.9514 | 0.9388 | 0.9155 | 0.8692/0.8306 | 1.0000/1.0000/1.0000 | 1.0000/1.0000 |
| validation | 210 | 0.9668 | 0.9595 | 0.9410 | 0.9217/0.8833 | 1.0000/1.0000/1.0000 | 1.0000/1.0000 |
| holdout | 210 | 0.9398 | 0.9357 | 0.8836 | 0.8611/0.7750 | 1.0000/1.0000/1.0000 | 1.0000/1.0000 |

| Split | Category | Docs | Overall | NID | Table F1 | Heading F1 |
|---|---|---:|---:|---:|---:|---:|
| dev | borderless_table | 60 | 0.9207 | 0.8954 | 0.8667 | 1.0000 |
| dev | columns | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | empty_cells | 60 | 0.9444 | 0.9684 | 0.8648 | 1.0000 |
| dev | headings | 90 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | japanese | 60 | 0.9831 | 0.9493 | 1.0000 | 1.0000 |
| dev | multiline_cells | 60 | 0.6603 | 0.5995 | 0.3814 | 1.0000 |
| dev | negative_heading | 60 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| dev | negative_table | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | ruled_table | 60 | 0.9938 | 0.9813 | 1.0000 | 1.0000 |
| dev | span_cells | 60 | 0.9887 | 0.9660 | 1.0000 | 1.0000 |
| validation | borderless_table | 20 | 0.9610 | 0.9330 | 0.9500 | 1.0000 |
| validation | columns | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | empty_cells | 20 | 0.9220 | 0.9661 | 0.8000 | 1.0000 |
| validation | headings | 30 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | japanese | 20 | 0.9833 | 0.9498 | 1.0000 | 1.0000 |
| validation | multiline_cells | 20 | 0.8041 | 0.7820 | 0.6302 | 1.0000 |
| validation | negative_heading | 20 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| validation | negative_table | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | ruled_table | 20 | 0.9938 | 0.9813 | 1.0000 | 1.0000 |
| validation | span_cells | 20 | 0.9882 | 0.9646 | 1.0000 | 1.0000 |
| holdout | borderless_table | 20 | 0.8768 | 0.8805 | 0.7500 | 1.0000 |
| holdout | columns | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | empty_cells | 20 | 0.8598 | 0.9394 | 0.6399 | 1.0000 |
| holdout | headings | 30 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | japanese | 20 | 0.9833 | 0.9500 | 1.0000 | 1.0000 |
| holdout | multiline_cells | 20 | 0.6662 | 0.6104 | 0.3882 | 1.0000 |
| holdout | negative_heading | 20 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| holdout | negative_table | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | ruled_table | 20 | 0.9935 | 0.9804 | 1.0000 | 1.0000 |
| holdout | span_cells | 20 | 0.9889 | 0.9666 | 1.0000 | 1.0000 |
