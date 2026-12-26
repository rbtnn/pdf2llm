# Synthetic PDF layout benchmark

| Split | Docs | Overall | NID | Table cell F1 | Table det P/R | Heading P/R/F1 | Number P/R |
|---|---:|---:|---:|---:|---:|---:|---:|
| dev | 1,530 | 0.9932 | 0.9795 | 1.0000 | 1.0000/1.0000 | 1.0000/1.0000/1.0000 | 0.9999/1.0000 |
| validation | 510 | 0.9943 | 0.9828 | 1.0000 | 1.0000/1.0000 | 1.0000/1.0000/1.0000 | 1.0000/1.0000 |
| holdout | 510 | 0.9942 | 0.9826 | 1.0000 | 1.0000/1.0000 | 1.0000/1.0000/1.0000 | 0.9998/1.0000 |

| Split | Category | Docs | Overall | NID | Table F1 | Heading F1 |
|---|---|---:|---:|---:|---:|---:|
| dev | borderless_multiline | 60 | 0.9969 | 0.9906 | 1.0000 | 1.0000 |
| dev | borderless_table | 60 | 0.9934 | 0.9801 | 1.0000 | 1.0000 |
| dev | columns | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | complex_spans | 60 | 0.9565 | 0.8694 | 1.0000 | 1.0000 |
| dev | cross_page_table | 60 | 0.9804 | 0.9413 | 1.0000 | 1.0000 |
| dev | empty_cells | 60 | 0.9914 | 0.9743 | 1.0000 | 1.0000 |
| dev | hard_headings | 60 | 0.9997 | 0.9990 | 1.0000 | 1.0000 |
| dev | hard_negative_heading | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | headings | 90 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | irregular_borderless_table | 90 | 0.9899 | 0.9697 | 1.0000 | 1.0000 |
| dev | japanese | 60 | 0.9831 | 0.9493 | 1.0000 | 1.0000 |
| dev | japanese_business | 120 | 0.9881 | 0.9643 | 1.0000 | 1.0000 |
| dev | japanese_vertical | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | mixed_columns | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | mixed_figure_table | 60 | 0.9897 | 0.9690 | 1.0000 | 1.0000 |
| dev | multi_table | 60 | 0.9865 | 0.9596 | 1.0000 | 1.0000 |
| dev | multiline_cells | 60 | 0.9968 | 0.9905 | 1.0000 | 1.0000 |
| dev | negative_heading | 60 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| dev | negative_table | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | numeric_negative | 90 | 0.9983 | 0.9950 | 1.0000 | 1.0000 |
| dev | ruled_table | 60 | 0.9938 | 0.9813 | 1.0000 | 1.0000 |
| dev | sidebar_notes | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| dev | span_cells | 60 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | borderless_multiline | 20 | 0.9970 | 0.9911 | 1.0000 | 1.0000 |
| validation | borderless_table | 20 | 0.9938 | 0.9814 | 1.0000 | 1.0000 |
| validation | columns | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | complex_spans | 20 | 0.9809 | 0.9428 | 1.0000 | 1.0000 |
| validation | cross_page_table | 20 | 0.9805 | 0.9415 | 1.0000 | 1.0000 |
| validation | empty_cells | 20 | 0.9926 | 0.9778 | 1.0000 | 1.0000 |
| validation | hard_headings | 20 | 0.9997 | 0.9990 | 1.0000 | 1.0000 |
| validation | hard_negative_heading | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | headings | 30 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | irregular_borderless_table | 30 | 0.9903 | 0.9709 | 1.0000 | 1.0000 |
| validation | japanese | 20 | 0.9833 | 0.9498 | 1.0000 | 1.0000 |
| validation | japanese_business | 40 | 0.9883 | 0.9649 | 1.0000 | 1.0000 |
| validation | japanese_vertical | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | mixed_columns | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | mixed_figure_table | 20 | 0.9897 | 0.9691 | 1.0000 | 1.0000 |
| validation | multi_table | 20 | 0.9866 | 0.9597 | 1.0000 | 1.0000 |
| validation | multiline_cells | 20 | 0.9968 | 0.9905 | 1.0000 | 1.0000 |
| validation | negative_heading | 20 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| validation | negative_table | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | numeric_negative | 30 | 0.9983 | 0.9950 | 1.0000 | 1.0000 |
| validation | ruled_table | 20 | 0.9938 | 0.9813 | 1.0000 | 1.0000 |
| validation | sidebar_notes | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| validation | span_cells | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | borderless_multiline | 20 | 0.9970 | 0.9909 | 1.0000 | 1.0000 |
| holdout | borderless_table | 20 | 0.9936 | 0.9809 | 1.0000 | 1.0000 |
| holdout | columns | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | complex_spans | 20 | 0.9809 | 0.9428 | 1.0000 | 1.0000 |
| holdout | cross_page_table | 20 | 0.9805 | 0.9415 | 1.0000 | 1.0000 |
| holdout | empty_cells | 20 | 0.9922 | 0.9767 | 1.0000 | 1.0000 |
| holdout | hard_headings | 20 | 0.9997 | 0.9990 | 1.0000 | 1.0000 |
| holdout | hard_negative_heading | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | headings | 30 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | irregular_borderless_table | 30 | 0.9903 | 0.9708 | 1.0000 | 1.0000 |
| holdout | japanese | 20 | 0.9833 | 0.9500 | 1.0000 | 1.0000 |
| holdout | japanese_business | 40 | 0.9883 | 0.9649 | 1.0000 | 1.0000 |
| holdout | japanese_vertical | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | mixed_columns | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | mixed_figure_table | 20 | 0.9897 | 0.9691 | 1.0000 | 1.0000 |
| holdout | multi_table | 20 | 0.9866 | 0.9597 | 1.0000 | 1.0000 |
| holdout | multiline_cells | 20 | 0.9967 | 0.9900 | 1.0000 | 1.0000 |
| holdout | negative_heading | 20 | 0.9992 | 0.9977 | 1.0000 | 1.0000 |
| holdout | negative_table | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | numeric_negative | 30 | 0.9983 | 0.9950 | 1.0000 | 1.0000 |
| holdout | ruled_table | 20 | 0.9935 | 0.9804 | 1.0000 | 1.0000 |
| holdout | sidebar_notes | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
| holdout | span_cells | 20 | 1.0000 | 1.0000 | 1.0000 | 1.0000 |
